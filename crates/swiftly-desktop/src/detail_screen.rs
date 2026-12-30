//! The Detail screen (movie, episode) of the shared Rust UI, drawn from `DetailVm` parts for `touch`, `desktop` and `tv`,
//! pushed from a poster tap with the navigation spring. Also the shared page kit (`Pushed`, hero, play button, action
//! row, rails, file excerpt) the Series screen builds on. Numbers come from `ItemDetailView` (iOS), the Mac `DetailHero`
//! and the tvOS `DetailHeader`; differences are noted in the code.

use crate::art;
use crate::home::{BAR_SINCE, BAR_SPAN, Form, HeadBar, bar_strength, glass_ground, ramp};
use crate::home_data::Scenario;
use crate::hub::{HubSlot, HubSlotExt, RemoteSlot};
use crate::net::AppTransport;
use crate::title_data;
use crate::title_fade::TitleFade;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_design::tokens::{touch, tv};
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
    PlayAction, RowState, Tile,
};

/// The tv page edge (`TVSpec.edgePage`).
pub(crate) const TV_EDGE: f32 = 80.0;
/// Height of the hero picture on touch (`Theme.heroHeightValue`).
const HERO_TOUCH: f32 = 350.0;
/// Height of the Mac backdrop (`DetailPageMetric.heroImage`).
pub(crate) const HERO_DESKTOP: f32 = 454.0;
/// The Catalyst title page (iPad layout): the text column (`Theme.formWidth`), the play button's block (`readWidth` 700 x
/// `wideButtonShare` 0.5) and the picture's share of the page (`Backdrop.titleImageShare`).
pub(crate) const CATALYST_TITLE_COLUMN: f32 = 420.0;
pub(crate) const CATALYST_PRIMARY_WIDTH: f32 = 350.0;
/// Where the download card's top left lies against the top left of the field it grew out of, in layout points (measured on
/// `catalyst-film-laden.png`: the card at window x 384, y 344 over the "Laden" field).
const LOAD_CARD_DX: f32 = 10.8;
const LOAD_CARD_DY: f32 = -16.8;
pub(crate) const CATALYST_IMAGE_SHARE: f32 = 0.62;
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

/// [`txt`] in Onest: the Mac sets these lines with `.font(.swiftly(token))`, not with the Inter `Font.app`.
pub(crate) fn txt_onest(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
) -> Node {
    Node::text(
        cx,
        s,
        &TextStyle::from(st).onest(),
        color(c),
        lines,
        swiftly_text::Align::Start,
    )
}

/// [`txt`] with the type token's own line height in points (the Mac's `TypeToken.lineHeight`, e.g. 16 for the 13 pt steps).
pub(crate) fn txt_lh(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
    line: f32,
) -> Node {
    Node::text(
        cx,
        s,
        &TextStyle {
            line_height: swiftly_text::LineHeight::Points(line),
            ..TextStyle::from(st)
        },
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

/// [`txt_center`] in Onest (the package tile's caption: the default typeface of the parts).
pub(crate) fn txt_center_onest(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: usize,
) -> Node {
    Node::text(
        cx,
        s,
        &TextStyle::from(st).onest(),
        color(c),
        Some(lines),
        swiftly_text::Align::Center,
    )
}

pub(crate) fn rgba(c: swiftly_design::Colour, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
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
    /// The hues the head of a title stands in on this page, and what they are of (see [`Art::glow_for_head`]).
    head_tones: RefCell<HashMap<String, HeadHues>>,
}

/// The mood-colour hues under a title page.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HeadGlow {
    pub tones: Vec<f64>,
    /// The hues the page showed until the title named another picture: it goes over from them.
    pub before: Option<Vec<f64>>,
}

impl HeadGlow {
    /// Whether the page has no colour of its own (and had none).
    pub(crate) fn is_empty(&self) -> bool {
        self.tones.is_empty() && self.before.is_none()
    }
}

/// What the hues of a head were taken for: the head picture the title named, the tile picture they are of, the BlurHash.
#[derive(Clone)]
struct HeadHues {
    image: Option<swiftly_vm::ImageRef>,
    tile: Option<swiftly_vm::ImageRef>,
    blur: Option<String>,
    glow: HeadGlow,
}

/// The hues of what stands in the head's frame first, and the tile picture they are of.
fn first_hues(
    hub: &crate::hub::ImageHub,
    head: &Head,
) -> Option<(Vec<f64>, Option<swiftly_vm::ImageRef>)> {
    if let Some(own) = head.image.as_ref().and_then(|i| hub.tones(i)) {
        return Some((own, None));
    }
    let of_tile = head.stand.pictures.iter().find_map(|i| {
        let tones = hub.tones(i).filter(|t| !t.is_empty())?;
        Some((tones, Some(i.clone())))
    });
    of_tile.or_else(|| Some((hues_of_hash(hub, &head.stand)?, None)))
}

/// The hues of the BlurHash, if it is valid and has a colour.
fn hues_of_hash(hub: &crate::hub::ImageHub, stand: &Stand) -> Option<Vec<f64>> {
    let of_hash = stand.blur.as_deref().map(|b| hub.tones_of_blur(b));
    of_hash.filter(|t| !t.is_empty())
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
            head_tones: RefCell::default(),
        }
    }

    /// The same pictures for the library grid's tiles (`browse::grid_tile`).
    pub(crate) fn for_grid(&self) -> crate::browse::Art {
        crate::browse::Art::of(self.posters.clone(), Rc::clone(&self.hub))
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

    /// The logo of a title page (`TitleMark` under `arrivesStill`) on a page `page_w` wide. The place has the size of the `name` and
    /// stays empty while the logo is on its way, then it is there without a fade; the name shows only for a logo that does not come.
    fn title_logo(
        &self,
        logo: &swiftly_vm::ImageRef,
        (id, title): (&str, &str),
        page_w: f32,
        name: Node,
    ) -> Node {
        let max_w = page_w * crate::title_logo::PAGE_SHARE;
        let hub = self.hub.borrow().clone();
        let (seen, mark) = match hub.filter(|_| !self.blank.get()) {
            Some(hub) => match hub.title_logo(logo, max_w) {
                (RemoteSlot::Ready { image, .. }, (w, h), bleed) => {
                    let room = 2.0 * bleed;
                    // The halo of a dark logo lies over the edges of its place.
                    let mark = Node::image(image, w + room, h + room, 0.0).frame(
                        Some(w),
                        Some(h),
                        Alignment::CENTER,
                    );
                    (0.0, Some(mark))
                }
                (RemoteSlot::Loading, ..) => (0.0, None),
                (RemoteSlot::Failed, ..) => (1.0, None),
            },
            None => {
                let demo = self.node_for(Some(logo), true, id, max_w.min(280.0), 56.0, 0.0);
                (0.0, Some(demo))
            }
        };
        let name = name
            .frame(Some(max_w), None, Alignment::LEADING)
            .opacity(seen, swiftly_ui::Motion::Instant);
        let mut layers = vec![name];
        layers.extend(mark);
        Node::zstack(Alignment::LEADING, layers)
            .flex_frame(FlexFrame {
                min_h: Some(2.0 * crate::title_logo::ROW),
                align: Some(Alignment::BOTTOM_LEADING),
                ..FlexFrame::default()
            })
            .a11y_label(swiftly_ui::a11y::Role::Heading, title)
    }

    /// [`Art::node_for`] without the symbol a missing picture gets (`Picture(url:corner:)` on the Mac: the plain ground).
    pub(crate) fn node_plain(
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
        match hub {
            Some(hub) => hub.node_plain(image, w, h, radius),
            None => self.node(landscape, id, w, h, radius),
        }
    }

    /// [`Art::node_for`] for a Seerr hit: where no picture arrives, a colour plate with the title (`PicturePlate`).
    pub(crate) fn node_plate(
        &self,
        image: Option<&swiftly_vm::ImageRef>,
        title: &str,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Node {
        if self.blank.get() {
            return Node::rect(Color::CLEAR, radius).frame(Some(w), Some(h), Alignment::CENTER);
        }
        let hub = self.hub.borrow().clone();
        match hub {
            Some(hub) => hub.node_with_plate(image, w, h, radius, title),
            None => self.node(false, title, w, h, radius),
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

    /// The mood-colour hues of a title page's head: those of what stands in the frame first, and they stay as long as the page
    /// shows this picture. The loaded picture's own when it is there already, else those of the tile picture that stands in, else
    /// the BlurHash's (no download, `swiftly_images::tone::tones_from_blurhash`). Going over to the sharp picture's hues when it
    /// arrived changed the glow under a picture that already stood.
    ///
    /// A tile may name no head picture and know only the poster (its answer carries no thumbnail). When the title then names
    /// another picture than the one the hues are of, they are taken anew once, and the page goes over to them softly
    /// ([`HeadGlow::before`]). The same with a picture lent from another item ([`Head::lent`]): the poster's hues only stand
    /// until the lent picture's own are known.
    pub(crate) fn glow_for_head(&self, head: &Head) -> HeadGlow {
        let hub = self.hub.borrow().clone();
        let stand = &head.stand;
        let known = head.image.is_some() || !stand.pictures.is_empty() || stand.blur.is_some();
        let Some(hub) = hub.filter(|_| known && !self.blank.get()) else {
            return HeadGlow {
                tones: self.tones_for(head.image.as_ref(), &head.id),
                before: None,
            };
        };
        let mut all = self.head_tones.borrow_mut();
        let Some(kept) = all.get_mut(&head.id) else {
            // Nothing in the frame yet: asked again with the next build.
            let Some((tones, tile)) = first_hues(&hub, head) else {
                return HeadGlow::default();
            };
            let glow = HeadGlow {
                tones,
                before: None,
            };
            // The hues of a poster do not settle a lent picture.
            let of_image = !head.lent
                || head.image.as_ref().is_some_and(|i| {
                    hub.tones(i).is_some()
                        || tile.as_ref().is_some_and(|t| crate::hub::same_source(t, i))
                });
            let of = HeadHues {
                image: head.image.clone().filter(|_| of_image),
                tile,
                blur: stand.blur.clone(),
                glow: glow.clone(),
            };
            all.insert(head.id.clone(), of);
            return glow;
        };
        let Some(image) = &head.image else {
            return kept.glow.clone();
        };
        let same = |of: &swiftly_vm::ImageRef| of == image || crate::hub::same_source(of, image);
        let stays = match &kept.image {
            Some(of) => same(of),
            None => {
                kept.tile.as_ref().is_some_and(same)
                    || (!head.lent && (stand.blur.is_none() || stand.blur == kept.blur))
            }
        };
        if !stays {
            // Of the tile pictures only one of this very picture counts: the poster would give its colour again.
            let tile = stand.pictures.iter().find(|p| same(p));
            let tones = hub.tones(image).or_else(|| {
                let of_tile = tile.and_then(|p| hub.tones(p)).filter(|t| !t.is_empty());
                // An unchanged hash is still the poster's, not the lent picture's.
                let of_poster = head.lent && stand.blur == kept.blur;
                of_tile.or_else(|| {
                    if of_poster {
                        None
                    } else {
                        hues_of_hash(&hub, stand)
                    }
                })
            });
            // Not known yet: the old ones stand until they are.
            let Some(tones) = tones else {
                return kept.glow.clone();
            };
            if tones != kept.glow.tones {
                let old = std::mem::replace(&mut kept.glow.tones, tones);
                if kept.glow.before.is_none() {
                    kept.glow.before = Some(old);
                }
            }
        }
        if !stays || kept.image.is_none() {
            kept.image = Some(image.clone());
            kept.blur.clone_from(&stand.blur);
        }
        kept.glow.clone()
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
/// in a perceptual space, and the 0.8 % noise against banding is not laid over it). `alpha(y)` multiplies the strip. `fine`
/// is for the desktop pages: thin strips, so no stair shows from left to right across the page. When the hues of the page
/// change ([`HeadGlow::before`]) the mesh goes over to the new ones softly.
pub(crate) fn mood_strips(
    glow: &HeadGlow,
    since: f32,
    rows: (f32, f32),
    origin: f32,
    w: f32,
    alpha: impl Fn(f32) -> f32,
    fine: bool,
) -> Node {
    let (cells, height) = mood_cells(&glow.tones, since, rows, w, &alpha, fine);
    let paint = match &glow.before {
        Some(old) => {
            let old = mood_cells(old, since, rows, w, &alpha, fine).0;
            Paint::CellsTo(old.into(), cells.into())
        }
        None => Paint::Cells(cells.into()),
    };
    let mut mesh = Node::flexible().paint(paint);
    if glow.before.is_some() {
        mesh = mesh
            .chosen(true, swiftly_ui::feel::reveal())
            .chosen_from_next_frame();
    }
    mesh.frame(Some(w), Some(height), Alignment::CENTER)
        .padding(ins(rows.0 - origin, 0.0, 0.0, 0.0))
}

/// [`mood_strips`] of a desktop page that keeps its hues.
#[cfg(test)]
fn mood_strips_fine(
    tones: &[f64],
    since: f32,
    rows: (f32, f32),
    origin: f32,
    w: f32,
    alpha: impl Fn(f32) -> f32,
) -> Node {
    let glow = HeadGlow {
        tones: tones.to_vec(),
        before: None,
    };
    mood_strips(&glow, since, rows, origin, w, alpha, true)
}

/// The cells of the mesh and their height together: where they lie follows from the rows alone, never from the hues.
fn mood_cells(
    tones: &[f64],
    since: f32,
    (y0, y1): (f32, f32),
    w: f32,
    alpha: impl Fn(f32) -> f32,
    fine: bool,
) -> (Vec<([f32; 4], LinearGradient)>, f32) {
    let mesh = swiftly_images::mood::title_mesh(tones, f64::from(since));
    let total = since + swiftly_images::mood::RUN_OUT as f32;
    let at = |r: usize, c: usize| mesh.points[r * mesh.columns + c].color;
    let mut cells = Vec::new();
    let cell_w = w / (mesh.columns - 1) as f32;
    let mut y = 0.0;
    for r in 0..mesh.rows - 1 {
        let (ya, yb) = (
            mesh.points[r * mesh.columns].y * total,
            mesh.points[(r + 1) * mesh.columns].y * total,
        );
        let (lo, hi) = (ya.max(y0), yb.min(y1));
        if hi <= lo || yb <= ya {
            continue;
        }
        // Each strip is one flat colour from top to bottom, so its height decides the stairs the eye sees from left to right
        // across the page: a strip's step in colour must stay under the one level of the dither (14 pt strips showed as bands).
        let step = match (fine, y1 - y0 <= 300.0) {
            (true, true) => 2.0,
            (true, false) => 4.0,
            (false, true) => 5.0,
            (false, false) => 14.0,
        };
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
            let mut x = 0.0;
            for c in 0..mesh.columns - 1 {
                let (l, rr) = (mix(c), mix(c + 1));
                cells.push((
                    [x, y, cell_w, sb - sa],
                    LinearGradient {
                        start: l,
                        end: rr,
                        from: [0.0, 0.5],
                        to: [1.0, 0.5],
                    },
                ));
                x += cell_w;
            }
            y += sb - sa;
        }
    }
    (cells, y)
}

/// Whether a tone waits before the page draws it (`InTravel.land`): one that was not there at the first build (`first`) comes
/// when the push has settled. Then it stands at once: nothing inside a title page fades in when it arrives (`arrivesStill`,
/// `ImageMood.swift`). The backdrop is laid out at its final size from the first frame (`mood_strips` sizes by the page,
/// never by the tone), so nothing moves.
pub(crate) fn holds_tone(first: bool, travelling: bool) -> bool {
    travelling && !first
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
            // Catalyst: `Theme.margin(wide:)` = 28 (the iPad's page margin), not the native Mac's 36.
            edge: crate::desk::EDGE,
            sections: 24.0,
            // Catalyst rails: `Theme.railsWidth(wide:)` 172 x 258 posters, `tileSpacing` 12 apart.
            tile_gap: 12.0,
            poster: Size::new(172.0, 258.0),
            // Pictures and captions as on Start and in the library (`SwiftlyTile`): `Radius.tile`, `labelTile`, `captionSmall`.
            corner: crate::home::mac::RADIUS_POSTER,
            rail: dsk::TEXT_HEADING_RAIL,
            tile: crate::browse::metrics(env).title,
            small: crate::browse::metrics(env).small,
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
    // Shared draw-time values. Updating these does not rebuild or relayout the page.
    pub title_content: swiftly_ui::Fade,
    title_ground: swiftly_ui::Fade,
    pub title_header: swiftly_ui::Fade,
    /// How the bar of the page stands.
    pub header: HeadBar,
    /// Desktop: how far the page has scrolled, in whole points (the mood edge of the top bar samples the page colour there).
    pub offset: u16,
    /// The look's glow and how far the page has scrolled (only the playlist page draws it, like the Mac).
    pub glow: (crate::look_glow::Glow, u16),
    /// The overview is expanded.
    pub overview_open: bool,
    /// The viewer ("Gesehen von") whose words stand under the row (`WatchersStrip.picked`, the user id).
    pub watcher: Option<String>,
    /// Where the click was that opened the sheet in front (`MenuAtPointer`).
    pub sheet_at: Option<(f32, f32)>,
    /// The choice open over the request sheet (true: quality, false: folder) and where its click was.
    pub sheet_pick: Option<(bool, (f32, f32))>,
    /// A page of its own lies over this one (an opened request or report), and how its bar stands (`home::bar_strength`):
    /// Back closes it first.
    pub page_over: Option<u8>,
    /// The turn of the ring in place of a management list that is still being read (`SectionRing`).
    pub ring: Option<f32>,
    /// The Seerr title page's season list is open, and where it was asked for.
    pub season_pick: Option<(f32, f32)>,
    /// A sheet (more menu, version picker, season list) is open: 0 none, 1 more, 2 versions, 3 seasons.
    pub sheet: u8,
    /// Tab in front on the series page.
    pub tab: u8,
    /// The series page last changed what stands under its tabs by a tap on a tab, not by a season or "Mehr Folgen".
    pub tab_turned: bool,
    /// Focused key on tv.
    pub focus: Option<u64>,
    /// The anchored panel of the Mac (More, season list, tile and episode menus).
    pub menu: MenuController,
    more_owner: bool,
    /// The rail the pointer is over (its paging arrows show) and whether it can page left and right (`PagingRail`).
    pub rail_hover: Option<(String, bool, bool)>,
}

impl UiState {
    /// A shared controller also serves seasons, versions and tile menus.
    pub(crate) fn menu_for(&mut self, more: bool) -> &mut MenuController {
        self.more_owner = more;
        &mut self.menu
    }

    /// A tap on a viewer of `ws` shows their words under the row, a second one takes them away. True when `a` was one.
    pub(crate) fn watcher_tap(&mut self, ws: &[swiftly_vm::WatcherTile], a: &Action) -> bool {
        let Some(w) = ws
            .iter()
            .find(|w| *a == Action::from(format!("watcher:{}", w.user_id).as_str()))
        else {
            return false;
        };
        self.watcher =
            (self.watcher.as_deref() != Some(w.user_id.as_str())).then(|| w.user_id.clone());
        true
    }

    pub(crate) fn more_active(&self) -> bool {
        self.more_owner && self.menu.is_open() && !self.menu.is_flow()
    }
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

/// Which bar stands over an opened page.
pub(crate) enum HeadKind {
    /// Film, series, person (`DetailHeader`).
    Detail,
    /// A page with its name in large letters (`SubpageHeader`).
    Subpage,
    /// Genre, collection, playlist (`BlurHeader`).
    Grid,
}

/// The data of an opened page says which bar the page has.
pub(crate) trait Headed {
    fn head_kind(&self) -> HeadKind {
        HeadKind::Detail
    }

    /// The tones the page's glow takes while the look has no colour of its own ("Dynamisch"); `tones_of` gives those of a
    /// picture that has loaded. `None`: only the look's own glow.
    fn glow_tones(
        &self,
        _tones_of: &dyn Fn(&swiftly_vm::ImageRef) -> Option<Vec<f64>>,
    ) -> Option<Vec<f64>> {
        None
    }
}

impl Headed for Data {}

/// A `Ui` with a navigation stack (root list -> title page) around a data value `D`.
pub(crate) struct Pushed<D: Clone + PartialEq + Headed + 'static> {
    ui: Ui<PageParts<D>>,
    nav: Nav<Route>,
    /// The desktop pages over a section come and go as Catalyst's do; the other form factors travel with `nav`.
    title: Option<TitleFade>,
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
    /// The last [`Self::drain`] had an event or a chosen action to handle.
    pub(crate) had_events: bool,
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

impl<D: Clone + PartialEq + Headed + 'static> Pushed<D> {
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
            title: None,
            drive,
            data,
            sx,
            now: 0.0,
            hub,
            pointer: (0.0, 0.0),
            injected: Vec::new(),
            root_scrolls: usize::from(!bare),
            hovered_rail: None,
            had_events: false,
        };
        s.sync();
        s
    }

    pub(crate) fn for_title(mut self, overlay: bool) -> Self {
        if overlay && self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            self.title = Some(TitleFade::default());
        }
        self
    }

    /// A page that is no title page: on the desktop it stands at once ([`TitleFade::whole`]).
    pub(crate) fn for_page(mut self) -> Self {
        if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            self.title = Some(TitleFade::whole());
        }
        self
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
        let off = self.page_offset() as f32;
        self.sx.header = if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            match self.data.head_kind() {
                HeadKind::Detail => HeadBar::detail(off),
                HeadKind::Subpage => HeadBar::subpage(bar_strength(off, BAR_SINCE, BAR_SPAN)),
                HeadKind::Grid => HeadBar::grid(off),
            }
        } else {
            // Touch: 30 pt to full strength.
            HeadBar::touch(((off / 30.0).clamp(0.0, 1.0) * 8.0).round() as u8)
        };
        if self.sx.page_over.is_some() {
            let off = self
                .ui
                .scroll_of("detail-scroll")
                .map_or(0.0, |(o, _, _)| o as f32);
            self.sx.page_over = Some(bar_strength(off, BAR_SINCE, BAR_SPAN));
        }
        self.sx.offset = if self.ui.env().idiom == swiftly_ui::Idiom::Desktop {
            off.clamp(0.0, 4000.0).round() as u16
        } else {
            0
        };
        let glow_tones = self
            .data
            .glow_tones(&|img| self.hub.borrow().as_ref().and_then(|h| h.tones(img)));
        self.sx.glow = crate::look_glow::bar_state_with(off as f64, glow_tones.as_deref());
        // Place the pages first (the build below reads where they are), then tell the view only what changes its tree.
        // The bare root belongs to Suite. Keep the title in place at its full width
        // through its final pop frame. All other stacks use the usual Nav placement.
        let (layers, pages) = if let Some(title) = &self.title {
            let mut pages = Vec::with_capacity(2);
            pages.push((0, Route::Root));
            if title.open || title.moving {
                pages.push((1, Route::Page));
            }
            (Layers::at(1.0, pages.len()), pages)
        } else {
            (
                self.nav.layers(),
                self.nav.pages().map(|(s, r)| (s, *r)).collect(),
            )
        };
        self.drive.set(layers);
        self.ui.set_parts(PageParts {
            top: layers.top,
            below: layers.below,
            pages,
            data: self.data.clone(),
            sx: self.sx.clone(),
            pictures: self.hub.stamp(),
        });
    }

    /// The page offset of the title page (the scroll after the root list's; the demo root is a poster row with its own).
    pub(crate) fn page_offset(&self) -> f64 {
        if self.depth() > 1 || self.title.as_ref().is_some_and(|t| t.moving) {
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
        if let Some(title) = &mut self.title {
            // The page is built by the first frame, once, from the data and pictures it has by then: built here as well, the
            // click paid for two whole pages before anything moved.
            title.retarget(true, now);
            return;
        }
        if self.nav.depth() == 1 {
            self.nav.push(Route::Page, now);
        }
        self.sync();
    }

    pub(crate) fn pop(&mut self, now: f64) -> bool {
        let r = if let Some(title) = &mut self.title {
            title.retarget(false, now)
        } else {
            self.nav.pop(now)
        };
        self.sync();
        r
    }

    /// The title page is fully in and nothing moves: the page below is hidden.
    pub(crate) fn covers(&self) -> bool {
        if let Some(title) = &self.title {
            return title.open && !title.moving;
        }
        self.nav.depth() > 1 && !self.nav.is_animating()
    }

    /// While a title page slides in or out: how far the page below has moved back (points, negative) and its dim.
    pub(crate) fn below(&self) -> Option<(f32, f32)> {
        // Not `depth()`: that is already 1 while the page leaves, and the page behind must travel back into place then.
        if self.title.is_some() || self.nav.pages().count() < 2 {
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
        self.title
            .as_ref()
            .map_or_else(|| self.nav.depth(), |t| 1 + usize::from(t.open))
    }

    /// The data the page shows.
    pub(crate) fn data(&self) -> &D {
        &self.data
    }

    /// Takes the UI's events; the back swipe is handled here, taps are returned.
    pub(crate) fn drain(&mut self, now: f64) -> Vec<Action> {
        let width = self.ui.env().size.w;
        let mut taps = std::mem::take(&mut self.injected);
        let events = self.ui.take_events();
        self.had_events = !taps.is_empty() || !events.is_empty();
        for ev in events {
            if self.nav.handle(&ev, width, now) {
                continue;
            }
            if let UiEvent::Secondary { action, x, y } = &ev {
                self.pointer = (*x, *y);
                taps.push(*action);
            } else if let UiEvent::LongPress(a) = &ev {
                taps.push(*a);
            } else if let UiEvent::HoverChanged { action, entered } = &ev {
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
                    // The cast row pages by its own piece (`widthJePiece: 84 + 22`), the poster rows by tile and gap.
                    let step = if key == "cast" {
                        f64::from(CAST_PIECE)
                    } else if is_collection_row(&key) {
                        f64::from(swiftly_design::tokens_generated::touch::SIZE_POSTER_WIDTH + 16.0)
                    } else {
                        f64::from(look(self.ui.env()).poster.w + 16.0)
                    };
                    self.ui.scroll_key_by(
                        format!("rail-row:{key}").as_str(),
                        dir * RAIL_STEP_TILES * step,
                        now,
                    );
                } else if a == Action::from("open") {
                    self.push(now);
                } else if a == Action::from("back") && self.sx.page_over.is_some() {
                    taps.push(Action::from("sheet-close"));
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

    /// What of a text field lies at `(x, y)`.
    pub(crate) fn text_hit(&self, x: f32, y: f32) -> swiftly_ui::field::TextHit {
        self.ui.text_hit(x, y)
    }

    /// The window-point frame of the control `key`.
    pub(crate) fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    pub(crate) fn frame_list(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        if let Some(title) = &mut self.title {
            let value = title.sample(now);
            self.sx.title_content.set(value.content);
            self.sx.title_ground.set(value.ground);
            self.sx.title_header.set(value.header);
        } else {
            self.nav.update(now);
        }
        self.hub.open();
        self.sync();
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        let wants = self.wants_frame();
        (list, wants)
    }

    /// The page itself moves: it slides in or out.
    pub(crate) fn slides(&self) -> bool {
        self.nav.is_animating() || self.title.as_ref().is_some_and(|t| t.moving)
    }

    pub(crate) fn wants_frame(&self) -> bool {
        self.ui.needs_frame()
            || self.nav.is_animating()
            || self.hub.busy()
            || self.title.as_ref().is_some_and(|t| t.moving)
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
    /// The title as a logo picture, if the server has one (`titelAlsLogo` draws it instead of the name).
    pub logo: Option<swiftly_vm::ImageRef>,
    pub image: Option<swiftly_vm::ImageRef>,
    /// The picture belongs to another item (a series without one shows its next episode's still): the title's own poster and
    /// BlurHash are not of it.
    pub lent: bool,
    pub stand: Stand,
    pub title: String,
    pub secondary: String,
    pub overview: Option<String>,
    /// The title has not answered yet and no description is known: three quiet lines hold the description's place, so
    /// the text arriving later moves nothing under it.
    pub overview_wait: bool,
    pub directors: Vec<String>,
    pub label: String,
    /// The label is not final yet: the desktop's button shows the triangle alone, a screen reader still gets `label`.
    pub label_wait: bool,
    pub enabled: bool,
    /// Without an episode to play the desktop's button is grey (`SeriesView`: `.disabled`); a film's stays white.
    pub grey_off: bool,
    pub remaining: Option<String>,
    pub progress: Option<f32>,
    pub watched: bool,
    pub favorite: bool,
    pub fav_caption: String,
    pub download: Option<DownloadState>,
    /// How much of the copy is on this device, 0 to 1; `None` without a copy or while its size is unknown.
    pub download_share: Option<f32>,
    pub proof: Option<Proof>,
    /// The chips of the seed (stars, age rating) stand, the playback chip is still to come: a skeleton holds its place.
    pub proof_pending: bool,
    /// The plan has answered and says nothing (settled, not visible): the Mac then shows no stars and no age rating either.
    pub proof_quiet: bool,
    /// The More list is open: its field stays lit (set by the page from the menu state, not by the view model).
    pub more_open: bool,
    pub message: Option<String>,
    pub trailer: bool,
    /// The core lists two or more versions to play: only then Play takes the long press (the version menu). With one
    /// version (or none known yet) a press of any length is a tap.
    pub versions: bool,
    /// The public page of the title (TMDB, else IMDb): the share button's link (`ShareTitleLink`); none, no button.
    pub share: Option<String>,
}

pub(crate) struct Kit<'a> {
    pub cx: &'a Cx,
    pub env: &'a Env,
    pub lk: Look,
    pub art: &'a Art,
    pub icons: &'a Icons,
    /// The page's mood colour still waits for the push to settle ([`holds_tone`]); the picture it comes from waits with it.
    pub hold_mood: bool,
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

/// A chip of the proof row. Mac `SwiftlyBadge(.tinted)`: 25 high measured (13 type, 4 above and below), 10 side, symbol 13 and
/// text 13 regular 6 apart, corner 8.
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
        // Mac: the symbol is 13 pt type, its advance is 15 (the SF symbol's side space) with the star's ink 11 wide.
        kids.push(if mac {
            k.icons
                .node(i, 14.0, false, tint)
                .frame(Some(15.0), Some(16.0), Alignment::CENTER)
        } else {
            k.icons.node(i, 11.0, false, tint)
        });
    }
    let chip_style = swiftly_design::TextStyle {
        // `labelTile` through `SwiftlyBadgeLabel`: 13 regular, tracking 0.11, line 16 (so 16 + 4 + 4 = 24 high).
        tracking: if mac { 0.11 } else { k.lk.small.tracking },
        ..weight(k.lk.small, if mac { 13.0 } else { k.lk.small.size }, w)
    };
    kids.push(if mac {
        txt_lh(k.cx, s, chip_style, c, Some(1), 16.0).fixed_size(true, false)
    } else {
        txt(k.cx, s, chip_style, c, Some(1))
    });
    let side = if mac { 10.0 } else { 8.0 };
    Node::hstack(Align::Center, Some(if mac { 6.0 } else { 4.0 }), kids)
        .padding(ins(0.0, side, 0.0, side))
        .frame(
            None,
            // Mac: measured 25 pt in the Mac picture (257.5..282.5): the 13 pt line renders 17 high, not the token's 16.
            Some(if mac { 22.0 } else { 26.0 }),
            Alignment::CENTER,
        )
        .background(Node::rect(fill, 8.0), Alignment::CENTER)
}

/// The proof row (`ProofRow`): Direct Play mark or hint, rating, age rating; keeps its 26 pt even when empty.
pub(crate) fn proof_row(k: &Kit, h: &Head) -> Node {
    let mut kids = Vec::new();
    if let Some((direct, hint, rating, age)) = &h.proof {
        let mac = k.lk.form == Form::Desktop;
        let area = color(color::SURFACE_CONTROL);
        // Mac: every chip is the quiet text tone on 15 % of itself; touch and tv keep their own surfaces.
        let quiet = |c: swiftly_design::Colour| if mac { rgba(c, 0.15) } else { area };
        let (rate_c, rate_w) = if mac {
            (color::TEXT_SECONDARY, 400)
        } else {
            (color::TEXT_SECONDARY, 600)
        };
        let plain = quiet(rate_c);
        // Mac: stars and age rating stand while the row waits or the plan says something (`!settled || visible`).
        let titled = !(mac && h.proof_quiet);
        // Mac `ProofRow`: stars, age rating, then the playback mark last (its width is the only unknown).
        if let Some(r) = rating.as_ref().filter(|_| titled) {
            kids.push(mark(
                k,
                Some(("star.fill", color(rate_c))),
                r,
                rate_c,
                rate_w,
                plain,
            ));
        }
        if let Some(a) = age.as_ref().filter(|_| titled) {
            kids.push(mark(k, None, a, rate_c, rate_w, plain));
        }
        if mac {
            // The Mac shows no Direct Play chip, only a quiet "Umgewandelt" when the server converts; while the row waits
            // an invisible one keeps the place.
            let converting = swiftly_l10n::tr("Umgewandelt");
            if h.proof_pending {
                kids.push(
                    mark(k, None, converting, rate_c, rate_w, plain)
                        .opacity(0.0, swiftly_ui::Motion::Instant),
                );
            } else if !*direct && hint.is_some() && !h.proof_quiet {
                kids.push(mark(k, None, converting, rate_c, rate_w, plain));
            }
        } else if h.proof_pending {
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
            kids.push(mark(
                k,
                Some(("warning.fill", color(crate::look_glow::warning()))),
                hint,
                color::TEXT_PRIMARY,
                400,
                quiet(crate::look_glow::warning()),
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

/// The width of the label's place while the label is not final: the triangle stands 5.75 pt left of the button's middle on the
/// Mac (`series_desktop_loading`), half of the gap of 8 and of this.
const BLANK_LABEL_WIDTH: f32 = 3.5;

/// The primary button: white surface, label left, play triangle right (`PrimaryButtonStyle`); tv uses the focus pill.
pub(crate) fn play_button(k: &Kit, h: &Head, action: &str) -> Node {
    let lk = &k.lk;
    let on = h.enabled;
    // The Mac: a film's button is white from the first frame (the core holds an early press), a series without an episode to
    // play has the grey, disabled one (`SwiftlyButtonStyle.play`: `lockedFill` under the quietest text).
    let white = on || (lk.form == Form::Desktop && !h.grey_off);
    let (fg, bg) = if white {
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
        // `SwiftlyButtonStyle.play`: 280 x 56, pure white, corner 16, play 17 then the label 17 semibold, 8 apart, centred;
        // the watched share is a 3 pt line inside the lower edge (accent on black 8 %).
        let on_fill = if on {
            crate::look_glow::on_accent()
        } else {
            fg
        };
        let tri = k.icons.node("play.fill", 17.0, false, color(on_fill));
        // `SwiftlyButtonStyle` through `.app`: Onest, no tracking (Abspielen 99 on the reference, 102 in Inter).
        let label_style = swiftly_design::TextStyle {
            // `labelPrimary`.
            tracking: 0.15,
            ..weight(lk.body, 17.0, 600)
        };
        // `SeriesView.primaryButton`: until the label is final the button is blank but for the triangle, beside the room of the
        // hidden space that holds the label's place.
        let label = if h.label_wait {
            Node::fixed(BLANK_LABEL_WIDTH, 0.0)
        } else {
            txt_onest(k.cx, &h.label, label_style, on_fill, Some(1))
        };
        // The fill is `SwiftlyButtonStyle` minHeight 52 (`Size.primaryHeight`) inside the page's 56 frame, centred (measured on
        // the Mac picture: fill 52 in a 56 slot).
        // Catalyst: the button is 350 wide (`titleActionBlock`) and its own 52 high, no slot around it.
        let (w, slot) = (CATALYST_PRIMARY_WIDTH, 52.0_f32);
        let hgt = 52.0_f32;
        let row = Node::hstack(Align::Center, Some(8.0), vec![tri, label]).frame(
            Some(w),
            Some(hgt),
            Alignment::CENTER,
        );
        let mut layers = vec![
            Node::rect(if on { Color::WHITE } else { color(bg) }, 16.0).frame(
                Some(w),
                Some(hgt),
                Alignment::CENTER,
            ),
        ];
        if let Some(p) = h.progress.filter(|p| *p > 0.0 && on) {
            layers.push(
                Node::zstack(
                    Alignment::LEADING,
                    vec![
                        Node::rect(Color::new(0.0, 0.0, 0.0, 0.08), 0.0).frame(
                            Some(w),
                            Some(3.0),
                            Alignment::CENTER,
                        ),
                        Node::rect(color(crate::look_glow::accent()), 0.0).frame(
                            Some(w * p.clamp(0.0, 1.0)),
                            Some(3.0),
                            Alignment::CENTER,
                        ),
                    ],
                )
                .frame(Some(w), Some(hgt), Alignment::BOTTOM_LEADING),
            );
        }
        let surface = Node::zstack(Alignment::CENTER, layers).clipped_rounded(16.0);
        // Hover: the fill at 0.9 (a 10 % ground surface over the white); press 0.97 / 0.75; right click = the version menu.
        let n = row
            .background(surface, Alignment::CENTER)
            .key("play")
            .on_tap(Action::from(action))
            // Right click lists only the versions; with one version nothing opens.
            .on_secondary(Action::from(PLAY_MENU));
        let n = if h.label_wait {
            n.a11y_label(swiftly_ui::a11y::Role::Button, h.label.clone())
        } else {
            n
        };
        // A long press (touch) lists them too, but only when there is a choice: else a slow click must still play.
        let n = with_versions_hold(n, h);
        let n = if on {
            n.hover_surface(rgba(color::SURFACE_BASE, 0.10), 16.0)
                .press_style(PressStyle::Primary)
        } else {
            n.disabled(false).press_style(PressStyle::None)
        };
        return n.frame(Some(w), Some(slot), Alignment::CENTER);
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

/// Space between two fields of the Mac action row.
const RAIL_GAP: f32 = 5.0;

/// `.lineLimit(1).minimumScaleFactor(min)`: `st` scaled down so `text` fits `width` on one line, never below `min` of its
/// size (only then the line is cut).
pub(crate) fn fit_line(
    cx: &Cx,
    text: &str,
    st: swiftly_design::TextStyle,
    width: f32,
    min: f32,
) -> swiftly_design::TextStyle {
    let natural = cx
        .measure_text(
            text,
            &TextStyle::from(st),
            Some(1),
            swiftly_layout::Proposal::NIL,
        )
        .w;
    if natural <= width {
        return st;
    }
    let k = (width / natural).max(min);
    swiftly_design::TextStyle {
        size: st.size * k,
        tracking: st.tracking * k,
        ..st
    }
}

/// The ring the "Laden" field draws instead of its arrow while a copy is on its way (`DownloadGlyph`), and its share.
/// Nothing on the device and a finished copy keep the arrow.
fn load_ring(h: &Head) -> Option<(RowState, f32)> {
    let share = h.download_share.unwrap_or(0.0);
    match h.download? {
        DownloadState::Queued => Some((RowState::Waiting, share)),
        DownloadState::Loading(share) => Some((RowState::Loading, share)),
        DownloadState::Paused => Some((RowState::Paused, share)),
        DownloadState::Failed => Some((RowState::Failed, share)),
        DownloadState::Nothing | DownloadState::Ready => None,
    }
}

/// What a screen reader says after "Laden" (`downloadValue`): "geladen" when done, the percent while it loads.
fn load_value(h: &Head) -> Option<String> {
    match (h.download?, h.download_share) {
        (DownloadState::Nothing, _) => None,
        (DownloadState::Ready, _) => Some(swiftly_l10n::t("geladen")),
        (_, share) => share
            .map(|s| swiftly_l10n::plural("%lld Prozent geladen", (s * 100.0).round() as i64, &[])),
    }
}

/// The state and share of a stored title as the "Laden" field takes them. The share moves in the steps the ring draws, so
/// the page is not built again for less.
fn field_state(item: Option<&swiftly_downloads::DownloadItem>) -> (DownloadState, Option<f32>) {
    let Some(item) = item else {
        return (DownloadState::Nothing, None);
    };
    let share = item
        .share()
        .map(|s| crate::downloads_screen::widgets::ring_step(s as f32));
    let state = match RowState::from(item.state) {
        RowState::Waiting => DownloadState::Queued,
        RowState::Loading => DownloadState::Loading(share.unwrap_or(0.0)),
        RowState::Paused => DownloadState::Paused,
        RowState::Done => DownloadState::Ready,
        RowState::Failed => DownloadState::Failed,
    };
    (state, share)
}

/// One field of the action row; `field_w` is the width the Mac row gives it.
fn action_button(
    k: &Kit,
    key: &str,
    icon: &str,
    caption: &str,
    active: bool,
    field_w: f32,
) -> Node {
    action_field(k, key, icon, caption, active, field_w, None)
}

/// [`action_button`] with a download's `ring` in the place of its glyph.
fn action_field(
    k: &Kit,
    key: &str,
    icon: &str,
    caption: &str,
    active: bool,
    field_w: f32,
    ring: Option<(RowState, f32)>,
) -> Node {
    let glyph = |size: f32, tint| match ring {
        Some((state, share)) => {
            crate::downloads_screen::widgets::ring_face(k.cx, k.icons, Some(state), share, size)
        }
        None => k
            .icons
            .node(icon, size, !icon.ends_with(".fill"), color(tint)),
    };
    let lk = &k.lk;
    let tint = if active {
        crate::look_glow::accent()
    } else {
        color::TEXT_PRIMARY
    };
    match lk.form {
        Form::Touch => {
            // Icon 22 over the caption, no surface; the row distributes the fields (`ActionButton`, stretches).
            let ic = glyph(22.0, tint).frame(None, Some(36.0), Alignment::CENTER);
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
            // `.iconColumn` field of the title action row: glyph 20 over the word 13 tertiary, 5 apart, 52 high; the row
            // gives every field an equal share. White 6 % under the pointer, glyph and word at 0.55 while pressed.
            let ic = glyph(20.0, tint).frame(Some(20.0), Some(20.0), Alignment::CENTER);
            let cap = txt_center(
                k.cx,
                caption,
                // `TitleActionRow.swift`: one line, down to 0.8 of its size before it is cut ("Просмотрено").
                fit_line(k.cx, caption, weight(lk.small, 13.0, 400), field_w, 0.8),
                color::TEXT_TERTIARY,
                1,
            );
            wide(
                Node::vstack(Align::Center, Some(5.0), vec![ic, cap]).frame(
                    None,
                    Some(52.0),
                    Alignment::CENTER,
                ),
                Alignment::CENTER,
            )
            .a11y_label(swiftly_ui::a11y::Role::Button, caption)
            .key(key)
            .on_tap(Action::from(key))
            .hover_surface(Color::new(1.0, 1.0, 1.0, 0.06), 16.0)
            .press_style(PressStyle::Field)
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

/// What a press on the watchlist field asks for. While the server has not said whether the title is on the list the field
/// shows the resting word and a press does nothing (`titleActionRow`, TitleActionRow.swift).
pub(crate) fn watchlist_press(state: swiftly_vm::WatchlistState) -> Option<bool> {
    match state {
        swiftly_vm::WatchlistState::Loading => None,
        swiftly_vm::WatchlistState::On => Some(false),
        swiftly_vm::WatchlistState::Off => Some(true),
    }
}

/// The row of small actions: watchlist, download, trailer, watched, more.
pub(crate) fn action_rail(k: &Kit, h: &Head) -> Node {
    let mut kids = Vec::new();
    // The Mac shows the watchlist button only while the watchlist is switched on (`DetailView.swift:644`).
    let watchlist =
        k.lk.form != Form::Desktop || crate::live::current().is_none_or(|w| w.watchlist_shown());
    // The Mac row holds the fields that show (Merken, Gesehen, Laden, Mehr) in equal shares.
    let fields = 2 + usize::from(watchlist) + usize::from(h.download.is_some());
    let field_w = (CATALYST_PRIMARY_WIDTH - RAIL_GAP * (fields - 1) as f32) / fields as f32;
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
            field_w,
        ));
    }
    // Touch and the Catalyst Mac app have the "Laden" field next to Merkliste (`titleActionRow(downloadShown: actions?.download
    // != nil)`, reference is now Catalyst build 61: `catalyst-film-laden.png` shows four fields); tv keeps it in the More list only.
    let state = h.download.filter(|_| k.lk.form != Form::Tv);
    let download_field = state.map(|state| {
        let (icon, active) = match state {
            // `DownloadGlyph`: the tray with the arrow, outline only (the accent when a copy is there).
            DownloadState::Ready if k.lk.form == Form::Desktop => ("tray-arrow-down", true),
            _ if k.lk.form == Form::Desktop => ("tray-arrow-down", false),
            DownloadState::Ready => ("arrow-circle-down.fill", true),
            _ => ("arrow-circle-down", false),
        };
        let caption = swiftly_l10n::tr("Laden");
        let field = action_field(k, "download", icon, caption, active, field_w, load_ring(h));
        match load_value(h) {
            Some(value) => {
                let role = swiftly_ui::a11y::Role::Button;
                field.a11y(swiftly_ui::a11y::A11yNode::new("", role, caption).with_value(value))
            }
            None => field,
        }
    });
    // The Catalyst row is Merkliste, Gesehen, Laden, Mehr (`titleActionRow`); touch keeps Laden next to Merkliste.
    let mut download_field = download_field;
    if k.lk.form != Form::Desktop
        && let Some(f) = download_field.take()
    {
        kids.push(f);
    }
    // The Mac has no Trailer field: it is the first entry of the More list.
    if h.trailer && k.lk.form == Form::Touch {
        kids.push(action_button(
            k,
            "trailer",
            "monitor-play",
            swiftly_l10n::tr("Trailer"),
            false,
            field_w,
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
            swiftly_l10n::tr("Gesehen"),
            h.watched,
            field_w,
        ));
    }
    kids.extend(download_field);
    let mut more = action_button(
        k,
        "more",
        "dots-three",
        swiftly_l10n::tr("Mehr"),
        false,
        field_w,
    );
    if k.lk.form == Form::Desktop && h.more_open {
        // The field stays lit (white 12 %) while its list is open (`open: true`).
        more = more.background(
            Node::rect(Color::new(1.0, 1.0, 1.0, 0.12), 16.0),
            Alignment::CENTER,
        );
    }
    kids.push(more);
    let gap = match k.lk.form {
        Form::Touch => 8.0,
        Form::Desktop => RAIL_GAP,
        Form::Tv => 24.0,
    };
    let row = Node::hstack(Align::Start, Some(gap), kids);
    match k.lk.form {
        Form::Touch => wide(row, Alignment::LEADING),
        // The fields share the play button's width evenly.
        Form::Desktop => row.frame(Some(CATALYST_PRIMARY_WIDTH), None, Alignment::LEADING),
        Form::Tv => row,
    }
}

/// The overview, collapsed to three lines until tapped, and the "Regie" line.
/// Three quiet lines of the final size while the title has not answered (`DescriptionSlot`): the description arrives in
/// place, nothing under it moves.
/// One shape of a section that still waits (`Theme.fontVeryQuiet` at `tintFill`).
fn slot_shape(w: f32, h: f32, radius: f32) -> Node {
    Node::rect(rgba(color::TEXT_TERTIARY, 0.15), radius).frame(Some(w), Some(h), Alignment::CENTER)
}

fn description_slot(k: &Kit, mac: bool) -> Node {
    if mac {
        // `DescriptionSlot`: the room of three lines, on it from 4 down three bars 12 high and 8 apart, the last one 120 short.
        let width = capped(CATALYST_TITLE_COLUMN, k.env.size.w, k.lk.edge);
        let bar = |w: f32| slot_shape(w, 12.0, 4.0);
        return Node::vstack(
            Align::Start,
            Some(8.0),
            vec![bar(width), bar(width), bar((width - 120.0).max(0.0))],
        )
        .padding(ins(4.0, 0.0, 0.0, 0.0))
        .frame(
            Some(width),
            Some(3.0 * (15.0 * 1.21 + 3.0)),
            Alignment::TOP_LEADING,
        );
    }
    let (pitch, bar) = {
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
        Form::Desktop => capped(CATALYST_TITLE_COLUMN, k.env.size.w, k.lk.edge),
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
        Form::Desktop => capped(CATALYST_TITLE_COLUMN, k.env.size.w, k.lk.edge),
        Form::Tv => 900.0,
    };
    // Catalyst `CollapsibleText` (`Style.swift`): 15 regular in the primary colour, line spacing 3, three lines; a text that
    // needs more shows the cut with a "Mehr" row (accent, 28 high, 4 below the text), opened "Weniger".
    let style = if mac {
        TextStyle {
            line_height: swiftly_text::LineHeight::Points(15.0 * 1.21 + 3.0),
            ..TextStyle::from(weight(k.lk.body, 15.0, 400))
        }
        .onest()
    } else {
        TextStyle::from(k.lk.body)
    };
    let tone = if mac {
        color::TEXT_PRIMARY
    } else {
        color::TEXT_SECONDARY
    };
    let long = mac && {
        let l = k.cx.text.borrow_mut().layout(
            text,
            &style,
            Some(width),
            None,
            swiftly_text::Align::Start,
        );
        l.lines().len() > 3
    };
    let lines = if long && !open { Some(3) } else { lines };
    let body = Node::text(
        k.cx,
        text,
        &style,
        color(tone),
        lines,
        swiftly_text::Align::Start,
    )
    .frame(Some(width), None, Alignment::LEADING);
    // `withAnimation(Theme.leap)` around the toggle: the frame follows the text's height (three lines, or all of them), the rest
    // is clipped away, so the "Mehr" row below rises and falls with the text instead of jumping.
    let body = if long {
        let h =
            k.cx.text
                .borrow_mut()
                .layout(
                    text,
                    &style,
                    Some(width),
                    if open { None } else { Some(3) },
                    swiftly_text::Align::Start,
                )
                .height();
        body.animated_frame(
            Some(width),
            Some(h),
            Alignment::TOP_LEADING,
            swiftly_ui::feel::leap(),
        )
        .clipped()
    } else {
        body
    };
    let mut body = body.key("overview").on_tap(Action::from("overview"));
    if long {
        body = body.cursor(swiftly_ui::interact::Cursor::Pointer);
    }
    let half = 0.0_f32;
    let mut kids = vec![body];
    if long {
        let toggle = txt(
            k.cx,
            if open {
                swiftly_l10n::tr("Weniger")
            } else {
                swiftly_l10n::tr("Mehr")
            },
            weight(k.lk.tile, 13.0, 500),
            crate::look_glow::accent(),
            Some(1),
        )
        .frame(None, Some(28.0), Alignment::LEADING)
        .key("overview-toggle")
        .on_tap(Action::from("overview"));
        if mac {
            // "Mehr" stands 4 under the text (`CollapsibleText`: `Spacing.xs`), the director 8 under both.
            let text = kids.remove(0);
            kids.push(Node::vstack(Align::Start, Some(4.0), vec![text, toggle]));
        } else {
            kids.push(toggle);
        }
    }
    if !h.directors.is_empty() {
        let s = weight(k.lk.small, 12.0, 400);
        kids.push(Node::hstack(
            Align::Start,
            // Reference is now Catalyst build 61: `creditGap` = `Spacing.xs` (4; the 14 is tvOS only), the native Mac's 8 stood 4 too wide.
            Some(if mac { 4.0 } else { 5.0 }),
            vec![
                regie_txt(
                    k,
                    mac,
                    swiftly_l10n::tr("Regie"),
                    s,
                    color::TEXT_SECONDARY,
                    Some(1),
                ),
                regie_txt(
                    k,
                    mac,
                    &h.directors.join(", "),
                    s,
                    color::TEXT_PRIMARY,
                    Some(1),
                ),
            ],
        ));
    }
    Some(Node::vstack(Align::Start, Some(8.0 - half), kids))
}

/// The "Regie" row: Onest on the Mac (`.font(.swiftly(captionDefault))`), the ordinary Inter style elsewhere.
fn regie_txt(
    k: &Kit,
    mac: bool,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
) -> Node {
    if !mac {
        return txt(k.cx, s, st, c, lines);
    }
    Node::text(
        k.cx,
        s,
        &TextStyle::from(st).onest(),
        color(c),
        lines,
        swiftly_text::Align::Start,
    )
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

/// The picture itself runs out into the page mood (no cover over it, which would show its edge).
fn desktop_backdrop(k: &Kit, h: &Head, w: f32) -> Node {
    // Catalyst `TitleHeroTop` (iPad): the picture is `titleImageShare` of the page wide and 16:9.
    let bw = (w * CATALYST_IMAGE_SHARE).min(w);
    let bh = bw * 9.0 / 16.0;
    let mut picture = k.art.hero_for(h.image.as_ref(), &h.stand, &h.id, bw, bh);
    picture.fade_top_right = true;
    let layer = Node::hstack(Align::Start, Some(0.0), vec![Node::spacer(), picture]).frame(
        Some(w),
        Some(bh),
        Alignment::TOP_LEADING,
    );
    if k.hold_mood {
        layer.opacity(0.0, swiftly_ui::Motion::Instant)
    } else {
        layer
    }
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
            let tones = k.art.glow_for_head(h);
            if !tones.is_empty() {
                let since = height;
                let mood = mood_strips(
                    &tones,
                    since,
                    (since - 240.0, since),
                    since - 240.0,
                    w,
                    move |y| coverage((y - (since - 240.0)) / 240.0),
                    false,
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
            // The Catalyst title page (iPad layout, `TitleHeroTop` + `SeriesPageFrame`): the picture sits top right, `0.62` of
            // the page wide and 16:9, faded by the same two masks; the text column starts at the picture's middle (half of its
            // height from the page's width alone), is 420 wide (`titleColumn`) and starts at the page margin 28.
            let backdrop = desktop_backdrop(k, h, w);
            let col_w = CATALYST_TITLE_COLUMN.min((w - 2.0 * lk.edge).max(240.0));
            let top = w * CATALYST_IMAGE_SHARE * 9.0 / 32.0;
            // `Theme.titleLargeScaled` = `Font.appScaled(28, .bold)`: Onest on Catalyst (Küstenwache 307 px on the
            // reference, Onest at -0.59 draws 309, Inter 303).
            let name = || {
                txt_onest(
                    k.cx,
                    &h.title,
                    swiftly_design::tokens_generated::touch::TEXT_TITLE_LARGE,
                    color::TEXT_PRIMARY,
                    Some(3),
                )
            };
            let mut col = vec![
                // `TitleMark` on the title page measures 28 bold (the library's big title is 34), at most three lines;
                // with "Titel als Logo" on and a logo on the server it draws the logo (`title_logo.rs`).
                match h.logo.as_ref().filter(|_| crate::live::title_logo_shown()) {
                    Some(logo) => k.art.title_logo(logo, (&h.id, &h.title), w, name()),
                    None => name().frame(Some(col_w), None, Alignment::LEADING),
                },
                // `metaLine`: 12 regular, quiet, two lines at most; 4 under the name (Onest, no tracking: `.growing(12)`).
                txt_onest(
                    k.cx,
                    &h.secondary,
                    weight(lk.small, 12.0, 400),
                    color::TEXT_SECONDARY,
                    Some(2),
                )
                // 4 under the name plus what the name's own line (28 pt Onest) is taller than the glyphs; the bottom 0.6 keeps the
                // buttons where they were (the meta line stood 3.5 units low against the reference after the move to Onest).
                .padding(ins(5.0, 0.0, 0.6, 0.0)),
            ];
            col.extend(buttons);
            let block = Node::vstack(Align::Start, Some(0.0), col)
                .frame(Some(col_w), None, Alignment::TOP_LEADING)
                .padding(ins(top, lk.edge, 0.0, 0.0));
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
        Some(CATALYST_PRIMARY_WIDTH)
    };
    // Catalyst: the quiet line sits 16 + 4 above the chips (`lg` under the name block, `xs` over the column).
    let mut v = vec![proof_row(k, h).padding(ins(if tvf { 24.0 } else { 20.0 }, 0.0, 0.0, 0.0))];
    if tvf {
        v.push(
            Node::hstack(
                Align::Center,
                Some(24.0),
                vec![play_button(k, h, "play"), action_rail(k, h)],
            )
            .padding(ins(32.0, 0.0, 0.0, 0.0)),
        );
        let info = resume_info(k, h, primary_w.or(Some(420.0)));
        v.push(
            Node::vstack(Align::Start, Some(6.0), info.into_iter().rev().collect())
                .padding(ins(16.0, 0.0, 0.0, 0.0)),
        );
    } else {
        // Mac `buttonRail`: the play row over the action row, 12 apart. The
        // watched share is the line inside the button, so no resume block follows.
        v.push(
            // Catalyst `SeriesPageFrame`: `blockGap` 20 over the block, button and row `actionGap` 16 apart.
            Node::vstack(
                Align::Start,
                Some(16.0),
                vec![
                    Node::hstack(Align::Center, Some(0.0), vec![play_button(k, h, "play")]).frame(
                        None,
                        Some(52.0),
                        Alignment::LEADING,
                    ),
                    action_rail(k, h),
                ],
            )
            .padding(ins(20.0, 0.0, 0.0, 0.0)),
        );
    }
    if !tvf && let Some(d) = description(k, h, open) {
        // `sm` under the action block plus `blockGap` 20.
        v.push(d.padding(ins(28.0, 0.0, 0.0, 0.0)));
    }
    v
}

// ---- rails -----------------------------------------------------------------------------------------------------------

pub(crate) fn rail_title(k: &Kit, s: &str) -> Node {
    // The Mac's typeface (Inter) sets no tracking (`SwiftlyTypeface.app`); only Onest on the iPhone does.
    let st = if k.lk.form == Form::Desktop {
        swiftly_design::TextStyle {
            tracking: 0.0,
            ..k.lk.rail
        }
    } else {
        k.lk.rail
    };
    // Reference is now Catalyst build 61: `RailTitle` is `SwiftlyRailHeader` through `.app` (`heading.rail` 20 semibold in Onest, no
    // tracking): "Besetzung" read 2 % wider in Inter.
    let title = if k.lk.form == Form::Desktop {
        txt_onest(k.cx, s, st, color::TEXT_PRIMARY, Some(1))
    } else {
        txt(k.cx, s, st, color::TEXT_PRIMARY, Some(1))
    };
    title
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

/// What one page of the cast row moves per tile (`PagingRail(widthJePiece: 84 + 22, imageHeight: 84)`).
const CAST_PIECE: f32 = CAST_IMAGE + 14.0;
/// The height of the cast circle: the paging arrows sit on its middle.
pub(crate) const CAST_IMAGE: f32 = 88.0;
/// Catalyst `ExtraEntry`: a landscape tile 210 wide, 16:9.
const EXTRA_SIZE: Size = Size {
    w: 210.0,
    h: 210.0 * 9.0 / 16.0,
};

/// The extras of a series on their own tab (`SeriesView.extrasSection`): the landscape tiles in one row, without a heading.
pub(crate) fn extras_row(k: &Kit, tiles: &[Tile]) -> Node {
    let heading = Node::fixed(0.0, 0.0);
    tile_rail_with_heading(k, "extras", heading, tiles, true, tile_size(k, true))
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
    // Reference is now Catalyst build 61: the row's margin lies inside the scroller (`ScrollView { ... .padding(.horizontal,
    // margin) }`), so the clip is the page's own edge, the window's at the right.
    let edge = k.lk.edge;
    let row = Node::hstack(Align::Start, Some(spacing), kids).padding(ins(0.0, edge, 0.0, edge));
    segment_row(k, key, rail_title(k, title), row, height)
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
    // Reference is now Catalyst build 61: margin inside the scroller (see `segment`).
    let edge = k.lk.edge;
    let row = if k.lk.form == Form::Tv {
        Node::hstack(Align::Start, Some(spacing), (0..count).map(build).collect())
            .padding(ins(0.0, edge, 0.0, edge))
    } else {
        Node::lazy_stack(Axis::Horizontal, spacing, count, item, edge, edge, build)
    };
    segment_row(k, key, rail_title(k, title), row, height)
}

fn segment_row(k: &Kit, key: &str, heading: Node, row: Node, height: f32) -> Node {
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
        // `PagingRail` pads its content by `Spacing.xs` (4, `MacComponents.swift:469`); a tile that grows past it (the
        // posters) takes what it needs, the 84 pt cast circles stay at the Mac's 4.
        hover_room(if key == "cast" {
            CAST_IMAGE
        } else if is_collection_row(key) {
            collection_tile_size(k).h
        } else {
            k.lk.poster.h
        })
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
            let image_h = match key {
                "cast" => CAST_IMAGE,
                "extras" => EXTRA_SIZE.h,
                "watchers" => 60.0,
                _ if is_collection_row(key) => collection_tile_size(k).h,
                _ => k.lk.poster.h,
            };
            let at = grow + image_h / 2.0 - 17.0;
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
    // The search page's discover rails (Catalyst `SeerrDiscoverView.rail`, `Spacing.md` under the title and no room of its own for
    // the hover) read 14 from the title to the picture: the room above the row is already inside the row here.
    // The film and series pages' rows (`RailSection`: `VStack(spacing: md)` and no room of its own for the hover) read 12 from the
    // title to the picture, the room above the row included (reference is now Catalyst build 61: the cast circles stood 3.8 pt low
    // with 12 + the row's own 4).
    // Catalyst build 61, third measurement (anfragen, suche): the pictures stood 1.5 low under the same title, so 12.5 here and 1.5 more
    // between the rails (`discover_rails`) keep the second title where it was.
    let under_title = if k.lk.form == Form::Desktop && key.starts_with("rail-") {
        (12.5 - grow).max(0.0)
    } else if k.lk.form == Form::Desktop {
        (12.0 - grow).max(0.0)
    } else {
        12.0
    };
    let n = Node::vstack(
        Align::Start,
        Some(if k.lk.form == Form::Tv {
            20.0
        } else {
            under_title
        }),
        vec![
            heading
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

/// The picture of a tile in the page's rails.
fn tile_size(k: &Kit, landscape: bool) -> Size {
    let lk = &k.lk;
    if landscape && lk.form == Form::Desktop {
        EXTRA_SIZE
    } else if landscape {
        Size::new(lk.poster.h * 16.0 / 9.0, lk.poster.h * 0.72)
    } else {
        lk.poster
    }
}

/// The picture of a tile under "Teil der Sammlung": the Mac's `CollectionRail` gives its `SwiftlyTile` no width, so it has the
/// poster's own size, not the wider one of the other rails (`Theme.railsWidth`).
fn collection_tile_size(k: &Kit) -> Size {
    use swiftly_design::tokens_generated::touch::{SIZE_POSTER_HEIGHT, SIZE_POSTER_WIDTH};
    if k.lk.form == Form::Desktop {
        Size::new(SIZE_POSTER_WIDTH, SIZE_POSTER_HEIGHT)
    } else {
        k.lk.poster
    }
}

/// Whether the row `key` is a collection's.
fn is_collection_row(key: &str) -> bool {
    key.starts_with("collection:")
}

pub(crate) fn poster_tile(k: &Kit, t: &Tile, key: &str, landscape: bool) -> Node {
    sized_tile(k, t, key, landscape, tile_size(k, landscape))
}

/// [`poster_tile`] with a picture of `size` (a grid's flexible column).
pub(crate) fn sized_tile(k: &Kit, t: &Tile, key: &str, landscape: bool, size: Size) -> Node {
    let lk = &k.lk;
    let mut img = placeholder_symbol(k, t, size).unwrap_or_else(|| {
        k.art.node_for(
            t.image.as_ref(),
            landscape,
            &t.id,
            size.w,
            size.h,
            lk.corner,
        )
    });
    if lk.form != Form::Desktop {
        img = img.paint(Paint::Stroke {
            color: color(color::BORDER_TILE),
            width: 1.0,
            radius: lk.corner,
        });
    }
    if lk.form == Form::Desktop {
        // Mac `PosterCell(progress:, mark:)`: the corner mark (watched, open episodes, seasons) and the progress bar.
        if let Some(mark) = crate::browse::tile_mark(k.cx, k.icons, t) {
            img = img.overlay(mark, Alignment::TOP_TRAILING);
        }
        if let Some(share) = t.progress.filter(|p| *p > 0.0) {
            img = img.overlay(
                crate::home::tile_progress(size.w, lk.corner, share),
                Alignment::BOTTOM_LEADING,
            );
        }
    }
    let mut lines = vec![
        txt(
            k.cx,
            &t.title,
            lk.tile,
            crate::browse::title_ink(lk.form, &t.badges),
            Some(1),
        )
        .frame(Some(size.w), None, Alignment::LEADING),
    ];
    if let Some(s) = &t.subtitle {
        // The Mac's second line has monospaced digits (`monospacedSubtitle`), as on Start and in the library.
        let line = if lk.form == Form::Desktop {
            let start = swiftly_text::Align::Start;
            crate::home::tabular_text(k.cx, s, lk.small, color::TEXT_TERTIARY, Some(1), start)
        } else {
            txt(k.cx, s, lk.small, color::TEXT_TERTIARY, Some(1))
        };
        lines.push(line.frame(Some(size.w), None, Alignment::LEADING));
    }
    let mut n = Node::vstack(
        Align::Start,
        Some(8.0),
        vec![img, Node::vstack(Align::Start, Some(2.0), lines)],
    )
    .key(key)
    .on_tap(Action::from(format!("tile:{}", t.row_key).as_str()));
    if lk.form == Form::Desktop {
        // Picture and caption grow together under the pointer (`SwiftlyTileButtonStyle`). A similar title and one of the
        // collection have the tile menu of every other page; an extra is no title of its own and has none.
        n = n.hover_grow();
        if !landscape {
            n = n.on_secondary(Action::from(format!("tilemenu:{}", t.row_key).as_str()));
        }
    } else {
        n = n.on_long_press(Action::from(format!("tilemenu:{}", t.row_key).as_str()));
    }
    if lk.form == Form::Tv {
        n = n.focusable(focus_id(key), Some(FocusLook::tile(lk.corner)));
    }
    n
}

/// The height of a row of tiles with a picture of `size`.
fn tile_row_height(k: &Kit, size: Size) -> f32 {
    // Desktop: the tile's text block is 34 (title 16 + 2 + line 15 + 1, `HomeView.swift:542`), the touch one 36.
    size.h
        + 8.0
        + if k.lk.form == Form::Desktop {
            34.0
        } else {
            36.0
        }
}

pub(crate) fn tile_rail(k: &Kit, key: &str, title: &str, tiles: &[Tile], landscape: bool) -> Node {
    let size = tile_size(k, landscape);
    tile_rail_with_heading(k, key, rail_title(k, title), tiles, landscape, size)
}

fn tile_rail_with_heading(
    k: &Kit,
    key: &str,
    heading: Node,
    tiles: &[Tile],
    landscape: bool,
    size: Size,
) -> Node {
    let edge = k.lk.edge;
    let row = if k.lk.form == Form::Desktop {
        // A collection can hold thousands of titles: only the tiles near the window are built.
        let (cx, env, icons, art) = (k.cx.clone(), *k.env, k.icons.clone(), k.art.clone());
        let (tiles, prefix, hold_mood) = (tiles.to_vec(), key.to_owned(), k.hold_mood);
        let item = Size::new(size.w, tile_row_height(k, size));
        Node::lazy_stack(
            Axis::Horizontal,
            k.lk.tile_gap,
            tiles.len(),
            item,
            edge,
            edge,
            move |i| {
                let k = Kit {
                    cx: &cx,
                    env: &env,
                    lk: look(&env),
                    art: &art,
                    icons: &icons,
                    hold_mood,
                };
                sized_tile(&k, &tiles[i], &format!("{prefix}:{i}"), landscape, size)
            },
        )
    } else {
        let kids = tiles
            .iter()
            .enumerate()
            .map(|(i, t)| sized_tile(k, t, &format!("{key}:{i}"), landscape, size))
            .collect();
        Node::hstack(Align::Start, Some(k.lk.tile_gap), kids).padding(ins(0.0, edge, 0.0, edge))
    };
    segment_row(k, key, heading, row, tile_row_height(k, size))
}

fn collection_heading(k: &Kit, action: &str, name: &str) -> Node {
    use swiftly_ui::a11y::{A11yNode, Role};

    let title = swiftly_l10n::tr("Teil der Sammlung");
    Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            Node::hstack(
                Align::Center,
                Some(dsk::SPACE_XS),
                vec![
                    rail_title(k, title),
                    k.icons
                        .node("caret-right", 13.0, false, color(color::TEXT_PRIMARY)),
                ],
            ),
            txt_onest(k.cx, name, k.lk.body, color::TEXT_SECONDARY, Some(1)),
        ],
    )
    .key(action)
    .a11y(A11yNode::new("", Role::Button, format!("{title}, {name}")).merged())
    .on_tap(Action::from(action))
    .focusable(focus_id(action), None)
    .focus_ring(color(crate::look_glow::accent()), dsk::RADIUS_SMALL)
}

/// `SwiftlyTile(person:)`: an 88 circle (`Theme.castWidth`), the name (two lines at most) and the role centred under it. No
/// picture: the person symbol on the area ground.
fn person_tile(k: &Kit, c: &CastTile, i: usize) -> Node {
    let m = crate::browse::metrics(k.env);
    let mut lines = vec![txt_center_onest(
        k.cx,
        &c.name,
        m.title,
        color::TEXT_PRIMARY,
        2,
    )];
    if let Some(r) = c.role.as_ref().filter(|r| !r.is_empty()) {
        lines.push(txt_center_onest(k.cx, r, m.small, color::TEXT_TERTIARY, 1));
    }
    let portrait = if c.image.is_none() && k.art.hub.borrow().is_some() {
        Node::rect(color(color::SURFACE_CONTROL), CAST_IMAGE / 2.0)
            .frame(Some(CAST_IMAGE), Some(CAST_IMAGE), Alignment::CENTER)
            .overlay(
                k.icons.node("user", 44.0, true, color(color::TEXT_PRIMARY)),
                Alignment::CENTER,
            )
    } else {
        k.art.node_for(
            c.image.as_ref(),
            false,
            &c.id,
            CAST_IMAGE,
            CAST_IMAGE,
            CAST_IMAGE / 2.0,
        )
    };
    Node::vstack(
        Align::Center,
        Some(8.0),
        vec![portrait, Node::vstack(Align::Center, Some(2.0), lines)],
    )
    .frame(Some(CAST_IMAGE), None, Alignment::TOP)
    .key(format!("cast:{i}").as_str())
    .on_tap(Action::from(format!("person:{}", c.row_key).as_str()))
    .hover_grow()
}

/// The height of a [`person_tile`]: circle, 8, the name on one or two lines, 2 and the role.
fn person_tile_height(k: &Kit, c: &CastTile) -> f32 {
    let m = crate::browse::metrics(k.env);
    let line = |s: &str, st: swiftly_design::TextStyle, lines: usize| {
        let room = swiftly_layout::Proposal::new(Some(CAST_IMAGE), None);
        k.cx.measure_text(s, &TextStyle::from(st).onest(), Some(lines), room)
            .h
    };
    let role = c.role.as_ref().filter(|r| !r.is_empty());
    CAST_IMAGE + 8.0 + line(&c.name, m.title, 2) + role.map_or(0.0, |r| 2.0 + line(r, m.small, 1))
}

/// The least and the greatest width of a column of the cast grid (`personTile`, `personTileMax`).
const PERSON_COLUMN: (f32, f32) = (84.0, 110.0);

/// The columns of the cast grid (`GridItem(.adaptive)`, `rowPadV` apart) on `usable` points: how many, and how wide each is.
fn person_columns(usable: f32) -> (usize, f32) {
    let (least, most) = PERSON_COLUMN;
    let n = (((usable + 14.0) / (least + 14.0)).floor() as usize).max(1);
    let w = (usable - (n - 1) as f32 * 14.0) / n as f32;
    (n, w.clamp(0.0, most))
}

/// The cast of a series on its own tab (`SeriesView.cast`): a grid of [`person_tile`]s, the rows `gridRowGap` (32) apart.
pub(crate) fn cast_grid(k: &Kit, cast: &[CastTile]) -> Node {
    let edge = k.lk.edge;
    let (per, w) = person_columns(k.env.size.w - 2.0 * edge);
    let mut tiles = cast
        .iter()
        .enumerate()
        .map(|(i, c)| person_tile(k, c, i).frame(Some(w), None, Alignment::CENTER));
    let mut rows = Vec::new();
    loop {
        let row: Vec<Node> = tiles.by_ref().take(per).collect();
        if row.is_empty() {
            break;
        }
        rows.push(Node::hstack(Align::Center, Some(14.0), row));
    }
    Node::vstack(Align::Start, Some(32.0), rows).padding(ins(0.0, edge, 0.0, edge))
}

/// The cast grid while the people are on their way: four round shapes of 76 over the bar of a name.
pub(crate) fn cast_grid_slot(k: &Kit) -> Node {
    let edge = k.lk.edge;
    let (per, w) = person_columns(k.env.size.w - 2.0 * edge);
    let kids = (0..per.min(4))
        .map(|_| {
            Node::vstack(
                Align::Center,
                Some(8.0),
                vec![
                    crate::home::load_field(76.0, 76.0, 38.0),
                    crate::home::load_field(60.0, 12.0, 4.0),
                ],
            )
            .frame(Some(w), None, Alignment::CENTER)
        })
        .collect();
    Node::hstack(Align::Start, Some(14.0), kids).padding(ins(0.0, edge, 0.0, edge))
}

pub(crate) fn cast_rail(k: &Kit, cast: &[CastTile]) -> Node {
    if k.lk.form == Form::Desktop {
        // Catalyst `castSection`: the tiles `rowPadV` (14) apart.
        let kids = cast
            .iter()
            .enumerate()
            .map(|(i, c)| person_tile(k, c, i))
            .collect();
        // The row is as tall as its tallest tile: a name on two lines makes room for its role.
        let height = cast
            .iter()
            .map(|c| person_tile_height(k, c))
            .fold(CAST_IMAGE + 8.0 + 34.0, f32::max);
        return segment(k, "cast", swiftly_l10n::tr("Besetzung"), kids, 14.0, height);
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
    let mac = k.lk.form == Form::Desktop;
    for r in &f.rows {
        let label = txt(k.cx, &r.label, st, color::TEXT_SECONDARY, Some(1));
        let value = if mac {
            // `SwiftlyFactRow`: the label keeps its width, the value has figures of one width and two lines at most; a longer
            // file name loses its middle, so its ending stays readable.
            Node::text(
                k.cx,
                &r.value,
                &swiftly_text::TextStyle::from(st)
                    .with_tabular()
                    .with_middle(),
                swiftly_ui::components::color(color::TEXT_PRIMARY),
                Some(2),
                swiftly_text::Align::End,
            )
        } else {
            txt(k.cx, &r.value, st, color::TEXT_PRIMARY, Some(1))
        };
        let row = Node::hstack(
            Align::Center,
            Some(if mac { 12.0 } else { 14.0 }),
            vec![
                if mac {
                    label.fixed_size(true, false)
                } else {
                    label
                },
                Node::rest(),
                value,
            ],
        )
        .frame(None, Some(k.lk.row_height), Alignment::CENTER);
        kids.push(wide(row, Alignment::CENTER));
        kids.push(wide(line(), Alignment::CENTER));
    }
    Some(Node::vstack(Align::Start, Some(0.0), kids).padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge)))
}

/// `DisturbHint` inside a page of the desktop: what went wrong and the way to try again, centred on `width` points.
pub(crate) fn disturb_hint(k: &Kit, retry: &str, width: f32) -> Node {
    let (title, text) = crate::net::page_trouble(swiftly_l10n::tr(
        "%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?",
    ));
    crate::home::status_inline(k.cx, k.icons, "hard-drive-x", &title, &text, retry).frame(
        Some(width),
        None,
        Alignment::TOP,
    )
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

/// The words of a viewer (`Watcher.caption`): "2 × · 3 von 8 Folgen · gestern".
fn watcher_caption(w: &swiftly_vm::WatcherTile) -> String {
    let mut parts = Vec::new();
    if w.play_count > 1 {
        parts.push(format!("{} ×", w.play_count));
    }
    parts.extend(w.progress_text.clone());
    if let Some(at) = &w.last_watched {
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        parts.push(swiftly_vm::when_text(&tr, at));
    }
    parts.join(" · ")
}

/// The name, then the words (`Watcher.spoken`).
fn watcher_spoken(w: &swiftly_vm::WatcherTile) -> String {
    let caption = watcher_caption(w);
    if caption.is_empty() {
        w.name.clone()
    } else {
        format!("{}, {caption}", w.name)
    }
}

/// "Gesehen von" on Mac and tv (`WatcherAvatar`, `WatcherTile`): avatar with a ring track (white 18 %), initial 0.42 of the
/// inner disc semibold; Mac 60 with a 3 pt ring, 22 apart, tv 150 with a 5 pt ring and the name under it.
/// The accent arc runs from 12 o'clock clockwise (`Paint::Arc`, round caps). On tv name and caption fade in with the focus
/// (`opacity(focus ? 1 : 0)`, the 70 pt is reserved) and the tile grows with it.
/// On the Mac a tap shows the words of the viewer `picked` under the row (`WatchersStrip`).
/// Design name: WatcherAvatar
pub(crate) fn watchers_rail(k: &Kit, ws: &[swiftly_vm::WatcherTile], picked: Option<&str>) -> Node {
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
            let disc = if w.image.is_some() && k.art.hub.borrow().is_some() {
                k.art.node_for(
                    w.image.as_ref(),
                    false,
                    &w.user_id,
                    inner,
                    inner,
                    inner / 2.0,
                )
            } else {
                txt_center(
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
                )
            };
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
                let hidden = |c: swiftly_design::Colour| rgba(c, 0.0);
                let name = focus_tint(
                    txt_center(k.cx, &w.name, k.lk.tile, color::TEXT_PRIMARY, 1),
                    hidden(color::TEXT_PRIMARY),
                    color(color::TEXT_PRIMARY),
                );
                let cap = focus_tint(
                    txt_center(
                        k.cx,
                        &watcher_caption(w),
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
            let tap = format!("watcher:{}", w.user_id);
            av.a11y_label(swiftly_ui::a11y::Role::Button, watcher_spoken(w))
                .key(tap.as_str())
                .on_tap(Action::from(tap.as_str()))
                .press_style(swiftly_ui::interact::PressStyle::Button)
        })
        .collect();
    let row = segment(
        k,
        "watchers",
        swiftly_l10n::tr("Gesehen von"),
        items,
        // `WatchersStrip`: `Spacing.md` between the rings.
        if tvf { 0.0 } else { 12.0 },
        if tvf { size + 70.0 } else { size },
    );
    let Some(w) = ws
        .iter()
        .find(|w| !tvf && Some(w.user_id.as_str()) == picked)
    else {
        return row;
    };
    let words = txt_onest(
        k.cx,
        &watcher_spoken(w),
        crate::browse::metrics(k.env).small,
        color::TEXT_SECONDARY,
        None,
    )
    .padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge));
    Node::vstack(
        Align::Start,
        Some(8.0),
        vec![row, words.reveal_as("watcher-words")],
    )
}

/// Everything below the head of a movie page, in the Swift order: watchers, cast, extras, collections, similar, file.
pub(crate) fn bottom(
    k: &Kit,
    b: &BottomPart,
    missing: &[swiftly_vm::SeerrTileCard],
    pad_top: f32,
) -> Node {
    let mut kids = bottom_head(k, b, None);
    kids.extend(bottom_rest(k, b, missing));
    bottom_stack(k, kids, pad_top)
}

/// The rows under the head, stacked as the page spaces its sections.
pub(crate) fn bottom_stack(k: &Kit, kids: Vec<Node>, pad_top: f32) -> Node {
    // Catalyst `RailSection`: every section carries `railsSpacing` (36) over itself; the rail rows here carry their own
    // hover room (4 above and below), measured 3.4 more than the Catalyst gap, so 32 stand between the rails.
    let gap = if k.lk.form == Form::Desktop {
        32.0
    } else {
        k.lk.sections
    };
    Node::vstack(Align::Start, Some(gap), kids).padding(ins(pad_top, 0.0, 0.0, 0.0))
}

/// The rows the page can show before the fresh title has answered: who watched it and the cast. What the seed knows
/// stands in; a row that is still to come keeps its final height as a placeholder, so the real row replaces it in place.
pub(crate) fn bottom_head(k: &Kit, b: &BottomPart, picked: Option<&str>) -> Vec<Node> {
    let mut kids = Vec::new();
    if !b.watchers.is_empty() && k.lk.form != Form::Touch {
        kids.push(watchers_rail(k, &b.watchers, picked));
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
    let cast_at = kids.len();
    if !b.cast.is_empty() {
        kids.push(cast_rail(k, &b.cast));
    } else if b.cast_pending && k.lk.form == Form::Desktop {
        kids.push(cast_slot(k));
    }
    // Mac order: Besetzung, then Gesehen von (`DetailView.swift:160-191`).
    if k.lk.form == Form::Desktop {
        kids.rotate_left(cast_at);
    }
    kids
}

/// The rails that need the fresh answers (extras, collections, similar titles, the file): they arrive after the page.
pub(crate) fn bottom_rest(
    k: &Kit,
    b: &BottomPart,
    missing: &[swiftly_vm::SeerrTileCard],
) -> Vec<Node> {
    let mut kids = Vec::new();
    if !b.extras.is_empty() {
        // `TitleRail(play: true)` shows the extras as posters like the other rails (`DetailView.swift:169`).
        kids.push(tile_rail(
            k,
            "extras",
            swiftly_l10n::tr("Extras"),
            &b.extras,
            true,
        ));
    }
    for c in &b.collections {
        let key = format!("collection:{}", c.id);
        let heading = if k.lk.form == Form::Desktop && !c.id.is_empty() {
            collection_heading(k, &format!("open-{key}"), &c.title)
        } else {
            rail_title(k, &c.title)
        };
        let size = collection_tile_size(k);
        kids.push(tile_rail_with_heading(
            k, &key, heading, &c.tiles, false, size,
        ));
    }
    if !(b.similar.is_empty() && missing.is_empty()) {
        // Own titles first, then the ones Seerr could fetch.
        let own = b.similar.iter().enumerate();
        let tiles = own
            .map(|(i, t)| poster_tile(k, t, &format!("similar:{i}"), false))
            .chain(missing.iter().enumerate().map(|(i, t)| {
                crate::pages_screen::seerr_views::seerr_tile_card(k, t, &format!("missing:{i}"))
            }))
            .collect();
        kids.push(segment(
            k,
            "similar",
            swiftly_l10n::tr("Ähnliche Titel"),
            tiles,
            k.lk.tile_gap,
            tile_row_height(k, tile_size(k, false)),
        ));
    } else if b.similar_failed && k.lk.form == Form::Desktop {
        // The hint stands right under the row's title (`DisturbHint(spacingTop: 0)`).
        kids.push(Node::vstack(
            Align::Start,
            Some(12.0),
            vec![
                rail_title(k, swiftly_l10n::tr("Ähnliche Titel"))
                    .padding(ins(0.0, k.lk.edge, 0.0, k.lk.edge)),
                disturb_hint(k, "retry-similar", k.env.size.w),
            ],
        ));
    } else if b.similar_failed {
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

/// The cast row before the title has answered (`CastSlot`): the heading and six circles, 12 apart, over the room of a name
/// on two lines and a role.
fn cast_slot(k: &Kit) -> Node {
    let kids = (0..6)
        .map(|_| slot_shape(CAST_IMAGE, CAST_IMAGE, CAST_IMAGE / 2.0))
        .collect();
    segment(
        k,
        "cast",
        swiftly_l10n::tr("Besetzung"),
        kids,
        12.0,
        CAST_IMAGE + 8.0 + 3.0 * 16.0,
    )
}

/// The "Gesehen von" row before the viewers have answered (`WatchersSlot`): the heading and three discs of the final size.
fn watchers_slot(k: &Kit) -> Node {
    let kids = (0..3).map(|_| slot_shape(60.0, 60.0, 30.0)).collect();
    segment(
        k,
        "watchers",
        swiftly_l10n::tr("Gesehen von"),
        kids,
        12.0,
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

/// The bar of a pushed page: on touch the back button and the title that fades in with the scroll (`DetailHeaderReader`), on the
/// desktop only the veil under the window's top row, on tv nothing (Menu goes back). `mood` is the bar's edge where a page has its own,
/// `None` the plain veil. Design name: DetailHeader
pub(crate) fn top_bar(k: &Kit, title: &str, bar: HeadBar, mood: Option<Node>) -> Node {
    let lk = &k.lk;
    if lk.form == Form::Tv {
        return Node::fixed(0.0, 0.0);
    }
    let s = f32::from(bar.title) / 8.0;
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
        let glass = glass_ground(k.env.size.w, h, bar.title, 0.7);
        return glass
            .overlay(wide(name, Alignment::TOP), Alignment::TOP)
            .overlay(back, Alignment::TOP_LEADING);
    }
    if lk.form == Form::Desktop {
        // The window's one row stands over every page (`desk::TopRow`: way back, search, share, profile), so the page itself only
        // brings the veil under it. The search field takes the middle: no small title comes there (`DetailHeader` with `pushedTopRow`).
        let edge = mood.unwrap_or_else(|| bar.backdrop());
        return wide(edge, Alignment::TOP_LEADING).frame(
            None,
            Some(2.0 * crate::desk::TOP_CENTER),
            Alignment::TOP_LEADING,
        );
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
    /// Similar films only Seerr knows, after the library's own in the rail.
    missing: Arc<Vec<swiftly_vm::SeerrTileCard>>,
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
    /// Whether the picture's hues are known: they may arrive after the page, which is then built again with them.
    tones: bool,
    /// `Theme.reveal` on the rails arriving after the first build (`withAnimation(Theme.reveal) { bottomPresent = true }`),
    /// read at draw time.
    bottom_fade: swiftly_ui::Fade,
}

/// The public page of a title for the share button (`ShareTitleLink.link`, HomeView.swift): TMDB's page when the item has a
/// TMDB id, else IMDb's; nothing for a title the server knows by neither. `json` is the item as the server sends it.
pub(crate) fn share_link(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let ids = v.get("ProviderIds")?;
    let id = |key: &str| ids.get(key)?.as_str().filter(|s| !s.is_empty());
    let kind = match v.get("Type")?.as_str()? {
        "Series" => Some("tv"),
        "Movie" => Some("movie"),
        _ => None,
    };
    if let (Some(kind), Some(tmdb)) = (kind, id("Tmdb")) {
        return Some(format!("https://www.themoviedb.org/{kind}/{tmdb}"));
    }
    id("Imdb").map(|imdb| format!("https://www.imdb.com/title/{imdb}"))
}

fn head_of(h: &HeroPart, a: &ActionsPart, trailer: bool) -> Head {
    Head {
        id: h.id.clone(),
        logo: h.logo.clone(),
        image: h.image.clone(),
        lent: false,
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
        label_wait: false,
        enabled: a.play.ready.is_ready(),
        grey_off: false,
        remaining: a.play.remaining.clone(),
        progress: a.play.progress,
        watched: a.watched,
        favorite: a.favorite,
        fav_caption: a.favorite_caption.clone(),
        download: a.download.as_ref().map(|d| d.state),
        download_share: None,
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
        proof_quiet: !a.proof.visible && matches!(a.proof.phase, swiftly_vm::ProofPhase::Settled),
        more_open: false,
        message: a.message.clone(),
        trailer,
        versions: false,
        share: None,
    }
}

/// The top bar of a film / series page. On the desktop it is the plain top veil of every page (`SwiftlyTopVeil`, `HeadBar::backdrop`),
/// like Catalyst's `DetailHeader`: the native Mac's mood-colour edge (`MoodHeaderEdge`) is not part of the Catalyst app, and at rest
/// it painted a red band along the top (reference is now Catalyst build 61: at (300,60) 26,14,19, the band made it 38,15,25).
pub(crate) fn title_top_bar(k: &Kit, h: &Head, _hold_mood: bool, sx: &UiState) -> Node {
    top_bar(k, &h.title, sx.header, None).driven_by(Rc::new(sx.title_header.clone()))
}

/// The message of a title page (a failed Merken, a refused plan) as the app's toast over the page.
pub(crate) fn message_toast(cx: &Cx, h: &Head) -> Node {
    use swiftly_ui::components::{toast, toast_layer};
    let message = h.message.as_deref();
    let message = message.map(|m| toast(cx, m, "message"));
    toast_layer(message.into_iter().collect())
}

pub(crate) fn title_ground(page: Node, sx: &UiState) -> Node {
    fill_frame(page, Alignment::TOP_LEADING).background(
        Node::rect(color(color::SURFACE_BASE), 0.0).driven_by(Rc::new(sx.title_ground.clone())),
        Alignment::CENTER,
    )
}

fn page(d: &Data, sx: &UiState, env: &Env, cx: &Cx, art: &Art, icons: &Icons) -> Node {
    let k = Kit {
        cx,
        env,
        lk: look(env),
        art,
        icons,
        hold_mood: d.hold_mood,
    };
    let head = Head {
        more_open: sx.more_active(),
        ..d.head.clone()
    };
    let h = &head;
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
                    bottom(&k, &d.bottom, &d.missing, 0.0)
                        .padding(ins(touch::RAILS_SPACING - touch::BLOCK_GAP, 0.0, 0.0, 0.0))
                        .driven_by(std::rc::Rc::new(d.bottom_fade.clone())),
                );
            }
            let since = if lk.pad { 420.0 } else { HERO_TOUCH };
            let tones = if d.hold_mood {
                HeadGlow::default()
            } else {
                art.glow_for_head(h)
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
                    mood_strips(&tones, since, (0.0, total), 0.0, env.size.w, |_| 1.0, false),
                    Alignment::TOP_LEADING,
                )
            }
        }
        Form::Desktop => {
            let top = hero(&k, h, hero_buttons(&k, h, sx.overview_open));
            let mut kids = vec![top];
            // The cast and viewers rows stand in frame 1 (the seed's rows, or placeholders of their final height) and the
            // real rows replace them in place; only the rails that arrive after the page fade in.
            let mut rows = bottom_head(&k, &d.bottom, sx.watcher.as_deref());
            if d.bottom.ready && !d.hold_bottom {
                rows.extend(
                    bottom_rest(&k, &d.bottom, &d.missing)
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
                HeadGlow::default()
            } else {
                art.glow_for_head(h)
            };
            if tones.is_empty() {
                stack
            } else {
                let total = HERO_DESKTOP + swiftly_images::mood::RUN_OUT as f32;
                stack.background(
                    mood_strips(
                        &tones,
                        HERO_DESKTOP,
                        (0.0, total),
                        0.0,
                        env.size.w,
                        |_| 1.0,
                        true,
                    ),
                    Alignment::TOP_LEADING,
                )
            }
        }
        Form::Tv => {
            let mut kids = vec![hero(&k, h, hero_buttons(&k, h, false))];
            if d.bottom.ready {
                kids.push(bottom(&k, &d.bottom, &d.missing, 0.0));
            }
            wide(
                Node::vstack(Align::Start, Some(0.0), kids),
                Alignment::TOP_LEADING,
            )
        }
    };
    let content = content.padding(ins(0.0, 0.0, bottom_pad, 0.0));
    let scroll = Node::scroll(Axis::Vertical, None, content).key("detail-scroll");
    let mut page =
        fill_frame(scroll, Alignment::TOP_LEADING).driven_by(Rc::new(sx.title_content.clone()));
    page = page.overlay(title_top_bar(&k, h, d.hold_mood, sx), Alignment::TOP);
    if let (Some(failure), Form::Desktop) = (d.hero.failure, lk.form) {
        // The fresh title never came (`page.trouble`): the whole page says so, with a way to ask again.
        let (title, text) = crate::net::failure_copy(failure, &crate::desk::card().server_name());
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
            .key("message");
        page = page.overlay(
            strip.padding(ins(env.safe.top + 56.0, 16.0, 0.0, 16.0)),
            Alignment::TOP,
        );
    }
    if lk.form == Form::Desktop {
        page = page.overlay(message_toast(cx, h), Alignment::TOP);
    }
    page = crate::desk::over(
        page,
        crate::desk::menu_over(&sx.menu, cx, env),
        Alignment::TOP_LEADING,
    );
    let sheet = match sx.sheet {
        1 => {
            let rows: Vec<(String, bool)> = d.menu.iter().map(|s| (s.clone(), false)).collect();
            Some(sheet(&k, &h.title, &rows, "menu"))
        }
        3 => {
            let rows: Vec<(String, bool)> =
                d.tile_rows.iter().map(|s| (s.clone(), false)).collect();
            Some(sheet(&k, &d.tile_title, &rows, "tmenu"))
        }
        4 => {
            let rows: Vec<(String, bool)> = d.devices.iter().map(|s| (s.clone(), false)).collect();
            Some(sheet(
                &k,
                swiftly_l10n::tr("Abspielen auf \u{2026}"),
                &rows,
                "tdev",
            ))
        }
        5 => Some(crate::load_panel::load_sheet(cx, icons, env, &d.load)),
        _ => None,
    };
    page = crate::desk::over(page, sheet, Alignment::CENTER);
    title_ground(page, sx)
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

pub(crate) struct CollectionTap {
    pub id: String,
    pub name: String,
    pub art: Option<&'static str>,
}

/// The Detail screen: a UI over a `DetailVm`, pushed from a poster of a list.
pub struct DetailScreen {
    host: Pushed<Data>,
    /// What was there at the first refresh: (rails, tone).
    first_ready: Option<(bool, bool)>,
    /// The push has settled once: later data is never held again (the pop must not pull rails out).
    settled_once: bool,
    /// The rails still fade in.
    rails_busy: bool,
    bottom_since: Option<f64>,
    alphas: (f32, f32),
    /// The rails' fade, read at draw time (`Data::bottom_fade`).
    bottom_fade: swiftly_ui::Fade,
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
    collection_req: Option<CollectionTap>,
    /// The similar or collection tile that was tapped (the Mac's `navigator.openIt(.title)`), once.
    tile_req: Option<Tile>,
    /// Seerr's part of the similar films, once the TMDB id is known (asked once, also without a connection).
    seerr: Option<crate::seerr_desk::SimilarFeed>,
    /// Which title Seerr was asked about, and with which connection.
    seerr_asked: crate::seerr_desk::Asked,
    /// The similar film only Seerr knows that was tapped, once.
    seerr_req: Option<swiftly_seerr::models::SeerrHit>,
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
    /// Whether the core was told that the title's file is on the device, and when that was last looked up (ms).
    sent_downloaded: Option<bool>,
    /// The download list and the title the "Laden" field was last read for.
    field_seen: Option<(u64, String)>,
    /// The state and share of this title's copy on the device, as the field shows them.
    field: (DownloadState, Option<f32>),
    looked_downloaded: f64,
    /// The list changes already reloaded for (`desk::list_changes`, the Mac's `pagesRefresh`).
    seen_changes: u64,
    /// Asks a silent server again (F-433).
    wait: crate::library_screen::TitleWait,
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

    /// A detail screen for the app. Its transparent root shows the previous page through the transition.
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
        })
        .for_title(bare);
        let mut s = DetailScreen {
            host,
            first_ready: None,
            settled_once: false,
            rails_busy: false,
            bottom_since: None,
            alphas: (1.0, 1.0),
            bottom_fade: swiftly_ui::Fade::default(),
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
            collection_req: None,
            tile_req: None,
            seerr: None,
            seerr_asked: crate::seerr_desk::Asked::default(),
            seerr_req: None,
            message_since: None,
            web_req: Vec::new(),
            resolving: None,
            notice: None,
            sent_options: crate::live::current().map(|w| title_data::live_detail_options(&w)),
            sent_downloaded: None,
            field_seen: None,
            field: (DownloadState::Nothing, None),
            looked_downloaded: 0.0,
            seen_changes: crate::desk::list_changes(),
            wait: crate::library_screen::TitleWait::new(crate::net::server_returns()),
        };
        s.refresh();
        s
    }

    fn data(vm: &DetailVm<AppTransport>) -> Data {
        let (hero, actions, bottom) = (vm.hero(), vm.actions(), vm.bottom());
        let mut head = head_of(&hero, &actions, true);
        head.versions = vm.versions().len() >= 2;
        head.share = vm.item_json().as_deref().and_then(share_link);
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
            missing: Arc::default(),
            head,
            loading,
            hold_bottom: false,
            hold_mood: false,
            tones: false,
            bottom_fade: swiftly_ui::Fade::default(),
        }
    }

    fn refresh(&mut self) {
        self.update_data();
        self.host.sync();
    }

    /// Reads the view model into the page's data; the next sync builds the page from it (in a frame `frame_list` does, once).
    fn update_data(&mut self) {
        self.menu = self.vm.more_menu();
        let mut d = Self::data(&self.vm);
        d.head.download_share = self.field.1;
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
        if let Some(feed) = &self.seerr {
            d.missing = feed.cards();
        }
        if let Some((m, _)) = &self.notice {
            d.head.message = Some(m.clone());
        }
        // `InTravel`: the Mac sets late data (the fetched title, the rails, the tone) only when the push has settled.
        if self.host.depth() > 1 && self.host.covers() {
            self.settled_once = true;
        }
        let travelling = self.host.depth() > 1 && !self.host.covers() && !self.settled_once;
        let tones = !self.art.glow_for_head(&d.head).is_empty();
        let first = *self.first_ready.get_or_insert((d.bottom.ready, tones));
        d.hold_bottom = travelling && !first.0;
        d.hold_mood = holds_tone(first.1, travelling);
        d.tones = tones;
        // The fade moves at draw time: the screen sets its value, the page is not built again for a step of it.
        d.bottom_fade = self.bottom_fade.clone();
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
        }
        self.rails_busy = bottom_alpha < 1.0;
        self.bottom_fade.set(bottom_alpha);
        self.alphas = (if d.hold_mood { 0.0 } else { 1.0 }, bottom_alpha);
        self.host.set_data(d);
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
        self.host.sx.menu_for(false).open(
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

    /// Puts the state of the copy on the device into the "Laden" field.
    fn show_field(&mut self, field: (DownloadState, Option<f32>)) {
        if self.field.0 != field.0 {
            self.vm.send(DetailIntent::DownloadState(field.0));
        }
        self.field = field;
    }

    /// A press on the "Laden" field of a title that has a copy here or on its way (`ringTap`). `false`: it has none, so
    /// the add sheet opens.
    fn steer_copy(&self) -> bool {
        let Some(w) = crate::live::current() else {
            return false;
        };
        let id = self.vm.hero().id.clone();
        let Some(item) = crate::live_downloads::entry(&w.core, &w.account, &id) else {
            return false;
        };
        if let Some(intent) = crate::live_downloads::ring_press(item.state.into(), &id) {
            let _ = crate::live_downloads::shared(&w.core, &w.account).send(intent);
        }
        true
    }

    /// Whether someone looks at the page: a page that lies under another one, under the player or in a window behind others asks nothing.
    pub(crate) fn set_front(&mut self, front: bool) {
        self.wait.set_front(front);
    }

    /// How often the page asked a silent server by itself.
    pub fn auto_retries(&self) -> u32 {
        self.wait.tries()
    }

    /// Asks a silent server for the whole page again (F-433), never one that refused.
    fn ask_again(&mut self, now: f64) {
        let answer = self.answer();
        if self.wait.due(crate::net::server_returns(), answer, now) {
            self.vm.send(DetailIntent::Load);
        }
    }

    /// What the server said to this page, for [`Self::ask_again`]: the core speaks for all its parts at once and never
    /// calls a refusal silence.
    fn answer(&self) -> crate::library_screen::Answer {
        use crate::library_screen::Answer;
        let part = self.vm.bottom();
        if part.waits_for_server {
            Answer::Offline
        } else if !part.ready {
            Answer::Pending
        } else {
            Answer::Settled
        }
    }

    /// What the core tells the host to do (the Mac's `DetailView.drain`): play, open a trailer page, open the add
    /// sheet, hand the title to another device, and the two "something changed on the server" notes.
    fn pump_effects(&mut self, now: f64) {
        use swiftly_vm::{DetailEffect as E, MenuKind};
        self.pump_resolve(now);
        if let Some(w) = crate::live::current() {
            if self.vm.hero().kind.as_deref() == Some("Movie")
                && let Some(tmdb) = self.vm.tmdb_id()
            {
                crate::seerr_desk::SimilarFeed::follow(
                    &mut self.seerr,
                    &mut self.seerr_asked,
                    &w.core,
                    tmdb,
                    || w.core.seerr_access(),
                );
            }
            let options = title_data::live_detail_options(&w);
            if self.sent_options.as_ref() != Some(&options) {
                self.sent_options = Some(options.clone());
                self.vm.send(DetailIntent::Options(Box::new(options)));
            }
            // The file on the device decides what Play does (`setDownloaded`): it starts without the server's versions.
            if self.sent_downloaded.is_none() || (now - self.looked_downloaded).abs() > 1000.0 {
                self.looked_downloaded = now;
                let on = w.plays_file(&self.vm.hero().id);
                if self.sent_downloaded.unwrap_or(false) != on {
                    self.vm.send(DetailIntent::Downloaded { on });
                }
                self.sent_downloaded = Some(on);
            }
            // The "Laden" field shows this title's copy on the device (`downloadEntries`): the ring while it loads, the
            // accent once it is there.
            let list = crate::live_downloads::device_version(&w.account.key());
            let id = self.vm.hero().id.clone();
            if !matches!(&self.field_seen, Some((v, i)) if *v == list && *i == id) {
                let entry = crate::live_downloads::entry(&w.core, &w.account, &id);
                self.show_field(field_state(entry.as_ref()));
                self.field_seen = Some((list, id));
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
                    // The Mac's menu sheet opens at the click that chose "Laden" (`MenuAtPointer`: the card's top left 18 under
                    // the spot). The spot is taken from the field that was pressed, not from the pointer: by the time the
                    // effect is drained the pointer may have moved on, and
                    // the card then flew to wherever it was (reference is now Catalyst build 61: `catalyst-film-laden.png`,
                    // the card 11 pt right of the field's left edge and 12 pt under its top).
                    let field = self.host.ui().frame_of("download").map(|f| (f[0], f[1]));
                    let at = field.map(|(fx, fy)| {
                        swiftly_layout::Rect::new(
                            fx + LOAD_CARD_DX,
                            fy + LOAD_CARD_DY - 18.0,
                            0.0,
                            0.0,
                        )
                    });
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

    /// The collection header activated from the film detail, once.
    pub(crate) fn take_collection(&mut self) -> Option<CollectionTap> {
        self.collection_req.take()
    }

    /// The similar or collection tile that was tapped, once: the title page of that tile opens next.
    pub fn take_tile(&mut self) -> Option<Tile> {
        self.tile_req.take()
    }

    /// The similar film only Seerr knows that was tapped, once: its Seerr page opens next.
    pub fn take_seerr(&mut self) -> Option<swiftly_seerr::models::SeerrHit> {
        self.seerr_req.take()
    }

    /// The "Laden" request of the last press, once: the rect of the field the add sheet grows out of (`None`
    /// when the page has not been laid out). The host builds a `LoadRequest::Add` from the live title.
    pub fn take_download(&mut self) -> Option<Option<swiftly_layout::Rect>> {
        self.download_req.take()
    }

    fn drain(&mut self, now: f64) {
        self.handle_events(now);
        self.refresh();
    }

    fn handle_events(&mut self, now: f64) {
        for a in self.host.drain(now) {
            let is = |s: &str| a == Action::from(s);
            let pressed = self
                .rail_tiles()
                .into_iter()
                .find(|t| is(&format!("tilemenu:{}", t.row_key)))
                .map(|t| t.id);
            let desktop = self.host.ui().env().idiom == swiftly_ui::Idiom::Desktop;
            if a == popover::DISMISS {
                self.host.sx.menu.close();
            } else if is("share") {
                // The desktop has no share sheet: the link of the title goes to the clipboard and the hint strip says so.
                if let Some(link) = self.vm.item_json().as_deref().and_then(share_link) {
                    let _ = crate::signin_flows::copy_text(&link);
                    crate::desk::post_hint(swiftly_l10n::tr("Kopiert").to_string());
                }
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
            } else if desktop
                && let Some(collection) = self
                    .vm
                    .bottom()
                    .collections
                    .iter()
                    .find(|c| !c.id.is_empty() && is(&format!("open-collection:{}", c.id)))
            {
                self.collection_req = Some(CollectionTap {
                    id: collection.id.clone(),
                    name: collection.title.clone(),
                    art: swiftly_library::LibraryGenre::art_to_type(self.vm.hero().kind.as_deref()),
                });
            } else if let Some(id) = self
                .vm
                .bottom()
                .extras
                .iter()
                .find(|t| is(&format!("tile:{}", t.row_key)))
                .map(|t| t.id.clone())
            {
                // Mac: an extra plays from the start instead of opening a page (`DV:157,282`).
                self.play_req = Some(crate::live_play::PlayRequest {
                    item_id: id.clone(),
                    since: 0.0,
                    source_id: None,
                });
                self.log.push(format!("play extra {id}"));
            } else if let Some(tile) = self
                .rail_tiles()
                .into_iter()
                .find(|t| is(&format!("tile:{}", t.row_key)))
            {
                // Mac `TitleRail` / `CollectionRail`: a tile opens that title's page (`navigator.openIt(.title)`).
                self.log.push(format!("open {}", tile.id));
                self.tile_req = Some(tile);
            } else if let Some(card) = self.seerr.as_ref().and_then(|feed| {
                let cards = feed.cards();
                (0..cards.len())
                    .find(|n| is(&format!("missing:{n}")))
                    .map(|n| cards[n].clone())
            }) {
                self.seerr_req = Some(crate::pages_screen::seerr_views::hit_of(&card));
            } else if is("play") {
                let action = self.vm.play(None);
                self.launch(action, None, now);
            } else if let Some(c) = self
                .vm
                .bottom()
                .cast
                .iter()
                .find(|c| is(&format!("person:{}", c.id)) || is(&format!("person:{}", c.row_key)))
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
                if let Some(on) = watchlist_press(self.vm.actions().watchlist) {
                    self.vm.send(DetailIntent::SetWatchlist { on });
                    crate::desk::note_list_change();
                }
            } else if is("watched") {
                self.vm.send(DetailIntent::SetWatched {
                    on: !self.vm.actions().watched,
                });
                crate::desk::note_list_change();
            } else if is("download") && crate::live::current().is_some() {
                // The live app: the view model answers with `OpenDownload`, the host opens the add sheet (as on the Mac).
                // The field itself steers a copy that is already there.
                if !self.steer_copy() {
                    self.vm.send(DetailIntent::DownloadPressed);
                }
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
            } else if desktop && let Some(id) = pressed {
                self.tile_id = Some(id);
                self.pop_tile_menu();
            } else if let Some(id) = pressed {
                self.tile_id = Some(id);
                self.host.sx.sheet = 3;
            } else if is("trailer") {
                self.host.sx.menu.close();
                self.vm.send(DetailIntent::Trailer);
            } else if is("more") {
                self.host.sx.sheet = 1;
            } else if self.host.sx.watcher_tap(&self.vm.bottom().watchers, &a) {
                // Their words stand under the row now, or are gone.
            } else if is("overview") {
                self.host.sx.overview_open = !self.host.sx.overview_open;
            } else if is("close-sheet") {
                self.host.sx.sheet = 0;
            } else if is("retry-similar") || is("retry") {
                self.vm.send(DetailIntent::RetrySimilar);
                self.vm.send(DetailIntent::Load);
            } else {
                if desktop {
                    self.host.sx.menu.close();
                }
                // After the menu closed: the devices of "Abspielen auf" open in its place.
                self.tile_menu_taps(&a);
                for i in 0..self.menu.len() {
                    if is(&format!("menu:{i}")) {
                        self.host.sx.sheet = 0;
                        self.vm.send(DetailIntent::Menu(self.menu[i].kind.clone()));
                    }
                }
                self.log.push(format!("tap {}", a.0));
            }
        }
    }

    /// Every tile of the rails. A tap names the tile's `row_key` (a title that stands twice in a rail is `id#2`), never
    /// its id alone.
    fn rail_tiles(&self) -> Vec<Tile> {
        let b = self.vm.bottom();
        b.similar
            .iter()
            .chain(b.extras.iter())
            .chain(b.collections.iter().flat_map(|c| c.tiles.iter()))
            .cloned()
            .collect()
    }

    /// The tile of a rail by id.
    fn rail_tile(&self, id: &str) -> Option<Tile> {
        self.rail_tiles().into_iter().find(|t| t.id == id)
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

    /// The menu of the tile a right click (or the menu key) named, at the pointer: the same as on Start and in a library.
    fn pop_tile_menu(&mut self) {
        let tile = self.tile_id.as_ref().and_then(|id| self.rail_tile(id));
        let mcx = crate::tile_menu::context_for(tile.as_ref());
        let items = crate::tile_menu::pop_items(Form::Desktop, &mcx, tile.as_ref());
        self.open_at_pointer(items);
    }

    fn open_at_pointer(&mut self, items: Vec<popover::MenuEntry>) {
        if items.is_empty() {
            return;
        }
        let (x, y) = self.host.pointer;
        self.host.sx.menu_for(false).open(
            items,
            Anchor::Pointer(swiftly_layout::Point::new(x, y)),
            swiftly_ui::feel::DROPDOWN_WIDTH,
            false,
        );
    }

    /// Picks of the tile menu on a rail (the popover, sheet 3 on touch) and of its device list (sheet 4); same entries as
    /// Library and Home.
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
                Entry::PlayOn if form == Form::Desktop => {
                    self.open_at_pointer(crate::desk::device_menu(&mcx.host.play_on, "tdev:"));
                }
                Entry::PlayOn => self.host.sx.sheet = 4,
                Entry::Together => self
                    .requests
                    .push(swiftly_vm::TileRequest::Together { id: id.clone() }),
                other => {
                    let Some(t) = tile.clone() else { continue };
                    match crate::tile_menu::run(&other, &t, &mcx) {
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
        // A box opens where the finger was, not where a mouse last moved.
        self.host.pointer = (x, y);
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
        // What was "there at the first build" is what the real pictures say, not the demo art the constructor saw.
        self.first_ready = None;
        self
    }

    /// Waits for every picture and applies it (headless goldens).
    pub fn settle_images(&mut self, now: f64) {
        self.host.hub.settle(now);
    }

    /// One frame at `now` ms: the vm's newest parts, then the UI and the push animation.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.host.now = now;
        self.update_data();
        if let Some(text) = &self.vm.actions().message {
            let since = *self.message_since.get_or_insert(now);
            if now - since >= swiftly_ui::components::toast_ms(text) {
                self.message_since = None;
                self.vm.send(DetailIntent::DismissMessage);
            }
        } else {
            self.message_since = None;
        }
        let mut r = self.host.frame_list(now);
        r.1 |= self.rails_busy || self.seerr.as_ref().is_some_and(|f| f.fills());
        self.handle_events(now);
        // Only when something came: a build after the frame was drawn is not seen, and the first frame of a page paid for the
        // whole page a second time.
        // The frame in which the page came to rest also counts: what waited for that (`settled_once`) starts from this moment.
        if self.host.had_events || (self.host.covers() && !self.settled_once) {
            self.refresh();
        }
        self.ask_again(now);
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
        // The last spot of the pointer: a menu choice opens its sheet there (`MenuAtPointer`).
        self.host.pointer = (x, y);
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

    /// The menu key and Shift+F10: the menu of the tile or button that has the keyboard focus, its first row highlighted.
    /// False when nothing opened.
    pub fn open_menu_at_focus(&mut self, now: f64) -> bool {
        if self.host.sx.menu.is_open()
            || self.host.sx.sheet != 0
            || !self.host.ui().secondary_at_focus(now)
        {
            return false;
        }
        self.drain(now);
        if !self.host.sx.menu.is_open() {
            return false;
        }
        let _ = self.host.sx.menu.key(popover::MenuKey::Down, now);
        true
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

    /// Whether the page has a link to share (the window's top row shows the button).
    pub fn can_share(&self) -> bool {
        self.host.data.head.share.is_some()
    }

    /// The top row's share button was pressed.
    pub(crate) fn press_share(&mut self) {
        self.host.injected.push(Action::from("share"));
    }

    /// The anchored panel (More, tile menu) is open.
    pub fn menu_open(&mut self) -> bool {
        self.host.sx.menu.is_open()
    }

    /// Opens the More box at the click (`SwiftlySheet(title:actions:)` in `MenuAtPointer`) under the film's title.
    fn open_more_menu(&mut self) {
        let items = crate::tile_menu::more_rows(&self.menu);
        let title = self.vm.hero().title.clone();
        let (x, y) = self.host.pointer;
        self.host
            .sx
            .menu_for(true)
            .open_boxed(items, title, swiftly_layout::Point::new(x, y));
    }

    /// Whether the page still slides in or out. Not [`Self::wants_frame`]: that also waits for every picture that loads
    /// anywhere in the window, and a page that has left would stay in front, unseen, and take the clicks.
    pub fn slides(&self) -> bool {
        self.host.slides()
    }

    /// An animation or a glide needs another frame.
    pub fn wants_frame(&self) -> bool {
        // The ring of a running download moves on; a page that has left does not wait for it.
        let loads = self.host.covers()
            && matches!(
                self.field.0,
                DownloadState::Queued | DownloadState::Loading(_)
            );
        // A press on Play that waits for the second read, or a title the app has not taken yet: the next frame goes on.
        let asked =
            self.resolving.is_some() || self.play_req.is_some() && crate::live::current().is_some();
        self.host.wants_frame()
            || asked
            || self.rails_busy
            || loads
            || self.seerr.as_ref().is_some_and(|f| f.fills())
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
        let Some(tile) = self.rail_tiles().into_iter().next() else {
            return false;
        };
        self.tile_id = Some(tile.id);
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
mod round2_tests {
    use super::*;

    fn demo() -> DetailScreen {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::new(env, Cx::deterministic(), Scenario::Ready);
        let _ = s.frame(0.0);
        s
    }

    #[test]
    fn only_the_more_button_owns_the_more_highlight() {
        let mut sx = UiState::default();
        let anchor = || Anchor::Pointer(swiftly_layout::Point::new(0.0, 0.0));
        sx.menu_for(true).open(vec![], anchor(), 260.0, false);
        assert!(sx.more_active());
        sx.menu.close();
        assert!(!sx.more_active());
        sx.menu_for(false).open_flow(vec![], 220.0, false);
        assert!(sx.menu.is_flow() && !sx.more_active());
        sx.menu_for(false).open(vec![], anchor(), 260.0, false);
        assert!(!sx.menu.is_flow() && !sx.more_active());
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

    /// A title the server names twice in a rail has the row keys `id` and `id#2`: both tiles take the click.
    #[test]
    fn both_tiles_of_a_title_that_stands_twice_in_a_rail_take_the_click() {
        let extra = r#"{"Id":"x1","Name":"Making of","Type":"Video","RunTimeTicks":9000000000}"#;
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        for n in 0..2 {
            let vm = title_data::detail_vm_with_extras(&format!("[{extra},{extra}]"));
            let keys: Vec<_> = vm
                .bottom()
                .extras
                .iter()
                .map(|t| t.row_key.clone())
                .collect();
            assert_eq!(keys, ["x1", "x1#2"]);
            let mut s = DetailScreen::from_vm(env, Cx::deterministic(), vm, false);
            let _ = s.frame(0.0);
            s.open(0.0);
            let mut now = 0.0;
            let mut run = |s: &mut DetailScreen, frames: usize| {
                for _ in 0..frames {
                    now += 16.0;
                    let _ = s.frame(now);
                }
                now
            };
            let mut at = run(&mut s, 90);
            let key = format!("extras:{n}");
            for _ in 0..80 {
                if (s.frame_of(&key)).is_some_and(|f| f[1] > 120.0 && f[1] + f[3] < 760.0) {
                    break;
                }
                s.wheel_scroll(640.0, 400.0, 0.0, 120.0, at);
                at = run(&mut s, 12);
            }
            let f = s.frame_of(&key).expect("the tile");
            assert!(f[1] > 120.0 && f[1] + f[3] < 760.0, "on screen: {f:?}");
            let (x, y) = (f[0] + f[2] / 2.0, f[1] + 40.0);
            s.touch_down(x, y, at);
            s.touch_up(x, y, at + 30.0);
            run(&mut s, 5);
            let play = s.take_play().unwrap_or_else(|| panic!("tile {n} plays"));
            assert_eq!(play.item_id, "x1");
        }
    }

    /// F-596: a similar title has the tile menu of every other page: at the pointer, with its entries carried out here, and
    /// "Abspielen auf" opens the devices in its place.
    #[test]
    fn a_similar_title_has_the_tile_menu() {
        use crate::tile_menu::{self, Entry};
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::new(env, Cx::deterministic(), Scenario::Ready);
        let _ = s.frame(0.0);
        s.open(0.0);
        let mut now = settle(&mut s, 0.0);
        now = settle(&mut s, now);
        for _ in 0..80 {
            if s.frame_of("similar:0")
                .is_some_and(|f| f[1] > 120.0 && f[1] + f[3] < 760.0)
            {
                break;
            }
            s.wheel_scroll(640.0, 400.0, 0.0, 120.0, now);
            now = settle(&mut s, now);
        }
        let f = s.frame_of("similar:0").expect("the tile");
        let (x, y) = (f[0] + f[2] / 2.0, f[1] + 40.0);
        let tile = s.vm.bottom().similar[0].clone();
        let mcx = tile_menu::context_for(Some(&tile));
        let list = tile_menu::entries(Form::Desktop, &mcx, Some(&tile));
        let row = |e: Entry| list.iter().position(|x| *x == e).expect("its row");
        let pick = |s: &mut DetailScreen, e: Entry, now: f64| {
            assert!(s.secondary_click(x, y, now), "the tile takes the click");
            assert!(s.host.sx.menu.is_open() && s.host.sx.menu.boxed().is_none());
            assert_eq!(s.host.sx.sheet, 0, "no touch sheet");
            let a = Action::from(format!("tmenu:{}", row(e)).as_str());
            s.host.injected.push(a);
            let _ = settle(s, now);
        };
        pick(&mut s, Entry::Play, now);
        assert!(!s.host.sx.menu.is_open());
        assert_eq!(s.take_play().map(|p| p.item_id), Some(tile.id.clone()));
        now += 1000.0;
        pick(&mut s, Entry::PlayOn, now);
        assert!(s.host.sx.menu.is_open(), "the devices");
        s.host.injected.push(Action::from("tdev:0"));
        let _ = settle(&mut s, now + 500.0);
        assert!(!s.host.sx.menu.is_open());
        assert_eq!(
            s.take_requests(),
            [swiftly_vm::TileRequest::PlayOn {
                id: tile.id.clone(),
                device: mcx.host.play_on[0].0.clone(),
            }]
        );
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
            hold_mood: false,
        }
    }

    const HASH_A: &str = "LEHV6nWB2yk8pyo0adR*.7kCMdnj";
    const HASH_B: &str = "LGF5]+Yk^6#M@-5c,1J5@[or[Q6.";

    /// A title's head with this picture (its id) and BlurHash.
    fn head_with(image: Option<&str>, blur: Option<&str>) -> Head {
        Head {
            id: "title".into(),
            image: image.map(|id| swiftly_vm::ImageRef {
                address: format!("http://h/Items/{id}/Images/Thumb?tag=t&maxWidth=1200&quality=90"),
                kind: swiftly_vm::ImageKind::Backdrop,
                wanted_width: 1200,
                wanted_height: 675,
            }),
            stand: Stand {
                pictures: Vec::new(),
                blur: blur.map(str::to_owned),
            },
            ..Head::default()
        }
    }

    /// Draws the head's picture and waits until it is there.
    fn load(w: &World, head: &Head) {
        for _ in 0..2 {
            let _ = w
                .art
                .hero_for(head.image.as_ref(), &head.stand, &head.id, 794.0, 446.0);
            w.art.hub.settle(16.0);
        }
    }

    /// The glow of a title page stays what it was when the first picture stood: the sharp picture brings no other one. A page
    /// opened with the picture there already takes the picture's own.
    #[test]
    fn the_glow_of_a_title_page_stays_when_the_sharp_picture_arrives() {
        let w = world(true);
        let head = head_with(Some("back1"), Some(HASH_A));
        let first = w.art.glow_for_head(&head);
        assert!(!first.tones.is_empty(), "the hash gives the glow at once");

        load(&w, &head);
        let own = w.art.tones_for(head.image.as_ref(), &head.id);
        assert!(
            !own.is_empty() && own != first.tones,
            "the sharp picture has its own"
        );
        assert_eq!(w.art.glow_for_head(&head), first, "the glow stays");

        // A new page over the same pictures.
        let mut again = Art::new(&w.cx);
        again.hub.clone_from(&w.art.hub);
        assert_eq!(again.glow_for_head(&head).tones, own);
    }

    /// The tile knew only the poster, the title names another picture: its hues are taken once, and from the old ones.
    #[test]
    fn the_glow_goes_over_once_when_the_title_names_another_picture_than_the_tile() {
        let w = world(true);
        let first = w.art.glow_for_head(&head_with(None, Some(HASH_A)));
        assert!(!first.tones.is_empty() && first.before.is_none());

        let head = head_with(Some("thumb1"), Some(HASH_B));
        let then = w.art.glow_for_head(&head);
        assert_eq!(
            then.tones,
            swiftly_images::tone::tones_from_blurhash(HASH_B)
        );
        assert_ne!(then.tones, first.tones);
        assert_eq!(then.before, Some(first.tones), "it goes over from the old");

        load(&w, &head);
        let own = w.art.tones_for(head.image.as_ref(), &head.id);
        assert!(!own.is_empty() && own != then.tones);
        assert_eq!(w.art.glow_for_head(&head), then, "once and no more");
    }

    /// The same with the poster already drawn: the hues of the poster do not stand for the other picture.
    #[test]
    fn the_glow_of_a_drawn_poster_gives_way_to_the_picture_the_title_names() {
        let w = world(true);
        let poster = head_with(Some("poster1"), None).image;
        let mut seed = head_with(None, Some(HASH_A));
        seed.stand.pictures.extend(poster.clone());
        let _ = w
            .art
            .node_for(poster.as_ref(), false, "poster1", 160.0, 240.0, 0.0);
        w.art.hub.settle(16.0);
        let first = w.art.glow_for_head(&seed);
        assert_eq!(first.tones, w.art.tones_for(poster.as_ref(), "poster1"));

        let mut head = head_with(Some("thumb1"), Some(HASH_B));
        head.stand.pictures.extend(poster);
        let then = w.art.glow_for_head(&head);
        assert_eq!(
            then.tones,
            swiftly_images::tone::tones_from_blurhash(HASH_B)
        );
        assert_eq!(then.before, Some(first.tones));
    }

    /// A series without a picture of its own shows its next episode's still: the poster's hues only stand until the still is
    /// loaded, whether the still was named from the start or later, and then the glow stays.
    #[test]
    fn the_glow_of_a_lent_picture_is_its_own_and_not_the_posters() {
        for named_at_once in [true, false] {
            let w = world(true);
            let mut head = head_with(Some("still1"), Some(HASH_A));
            head.lent = true;
            let first = w.art.glow_for_head(&if named_at_once {
                head.clone()
            } else {
                head_with(None, Some(HASH_A))
            });
            assert!(!first.tones.is_empty(), "the poster's stand at once");
            assert_eq!(w.art.glow_for_head(&head), first, "nothing better yet");

            load(&w, &head);
            let own = w.art.tones_for(head.image.as_ref(), &head.id);
            assert!(!own.is_empty() && own != first.tones);
            let then = w.art.glow_for_head(&head);
            assert_eq!(then.tones, own, "named at once: {named_at_once}");
            assert_eq!(then.before, Some(first.tones));
            assert_eq!(w.art.glow_for_head(&head), then, "once and no more");
        }
    }

    /// The title names the picture the tile's BlurHash was of: nothing changes, not even when it is loaded.
    #[test]
    fn the_glow_stays_when_the_title_names_the_picture_of_the_same_hash() {
        let w = world(true);
        let first = w.art.glow_for_head(&head_with(None, Some(HASH_A)));
        let head = head_with(Some("poster1"), Some(HASH_A));
        assert!(!first.tones.is_empty());
        assert_eq!(w.art.glow_for_head(&head), first);
        load(&w, &head);
        assert_eq!(w.art.glow_for_head(&head), first);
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

    /// Every caption of the action row with the width its line takes in full, in drawing order.
    fn captions(k: &Kit, n: &Node, out: &mut Vec<(String, f32)>) {
        for p in &n.paint {
            if let Paint::Text { text, style, .. } = p {
                let w =
                    k.cx.measure_text(text, style, Some(1), swiftly_layout::Proposal::NIL)
                        .w;
                out.push((text.clone(), w));
            }
        }
        for c in &n.children {
            captions(k, c, out);
        }
    }

    /// The words under the buttons of a film and a series page are never cut, in every language of the catalogue and in both
    /// states. The Linux package of 22.12. drew "Add to…" under the bookmark: the menu's "Add to Watchlist" in a field of
    /// 84 pt (the core sends the short word since, `the_bookmark_says_the_short_word_of_the_action_row`).
    #[test]
    fn no_caption_of_the_action_row_is_cut_in_any_language() {
        let w = world(false);
        let k = kit(&w);
        let field = (CATALYST_PRIMARY_WIDTH - 3.0 * 5.0) / 4.0;
        for lang in ["de", "en", "ru"] {
            swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(lang)));
            for on in [false, true] {
                let h = Head {
                    favorite: on,
                    watched: on,
                    fav_caption: swiftly_l10n::tr(if on {
                        "Gemerkt (Aktionszeile)"
                    } else {
                        "Merken (Aktionszeile)"
                    })
                    .to_owned(),
                    download: Some(DownloadState::Ready),
                    ..Head::default()
                };
                let mut seen = Vec::new();
                captions(&k, &action_rail(&k, &h), &mut seen);
                assert_eq!(seen.len(), 4, "{lang}: {seen:?}");
                for (word, wide) in &seen {
                    assert!(
                        *wide <= field,
                        "{lang}: {word} takes {wide} of {field} pt and is cut"
                    );
                }
            }
        }
        swiftly_l10n::set_thread_locale(None);
    }

    /// The "Laden" field follows the copy on the device: the arrow without one and with a finished one, the ring while it
    /// waits, loads, stands still or failed, and the words a screen reader adds.
    #[test]
    fn the_load_field_shows_how_far_the_copy_is() {
        use swiftly_downloads::{Art as Kind, DownloadItem, DownloadState as Stored};
        swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse("de")));
        let copy = |state: Stored, loaded: i64| {
            let mut item = DownloadItem::new("m1", "acc", Kind::Film, "Film", 1000, 0.0);
            item.state = state;
            item.loaded = loaded;
            field_state(Some(&item))
        };
        let head = |(state, share): (DownloadState, Option<f32>)| Head {
            download: Some(state),
            download_share: share,
            ..Head::default()
        };
        let quarter = head(copy(Stored::Loads, 250));
        assert_eq!(load_ring(&quarter), Some((RowState::Loading, 0.25)));
        assert_eq!(load_value(&quarter).as_deref(), Some("25 Prozent geladen"));
        let paused = head(copy(Stored::Halted, 500));
        assert_eq!(load_ring(&paused), Some((RowState::Paused, 0.5)));
        let ring = |h: &Head| load_ring(h).map(|r| r.0);
        assert_eq!(ring(&head(copy(Stored::Waits, 0))), Some(RowState::Waiting));
        assert_eq!(ring(&head(copy(Stored::Error, 0))), Some(RowState::Failed));
        let done = head(copy(Stored::Done, 1000));
        assert_eq!(load_ring(&done), None);
        assert_eq!(load_value(&done).as_deref(), Some("geladen"));
        let none = head(field_state(None));
        assert_eq!((load_ring(&none), load_value(&none)), (None, None));
        // The row really draws it: the loading field is another picture than the resting one.
        let w = world(false);
        let k = kit(&w);
        assert_ne!(
            nodes(&action_rail(&k, &quarter)),
            nodes(&action_rail(&k, &none))
        );
        swiftly_l10n::set_thread_locale(None);
    }

    /// The styles of the texts under `n` that read `word`.
    fn styles_of(n: &Node, word: &str, out: &mut Vec<TextStyle>) {
        for p in &n.paint {
            if let Paint::Text { text, style, .. } = p
                && text == word
            {
                out.push(*style);
            }
        }
        for c in &n.children {
            styles_of(c, word, out);
        }
    }

    /// F-298: the line under a tile has digits of one width (`monospacedSubtitle`), so "2011" and "2020" end at one place, in the
    /// title page's rails as on Start.
    #[test]
    fn the_years_under_the_rail_tiles_are_equally_wide() {
        let w = world(false);
        let k = kit(&w);
        let wide = |year: &str| {
            let mut t = tile("Movie", None, vec![], None);
            t.subtitle = Some(year.into());
            let mut styles = Vec::new();
            styles_of(&poster_tile(&k, &t, "r:0", false), year, &mut styles);
            assert_eq!(styles.len(), 1, "{year}");
            let nil = swiftly_layout::Proposal::NIL;
            k.cx.measure_text(year, &styles[0], Some(1), nil).w
        };
        assert!((wide("2011") - wide("2020")).abs() < 0.01);
        assert!((wide("1111") - wide("8888")).abs() < 0.01);
    }

    /// A title in a collection of 2000: the row builds the tiles near the window, not all of them.
    #[test]
    fn a_huge_collection_builds_only_the_tiles_near_the_window() {
        let w = world(false);
        let (art, icons) = (w.art.clone(), w.icons.clone());
        let tiles: Vec<Tile> = (0..2000)
            .map(|i| Tile {
                id: format!("t{i}"),
                row_key: format!("t{i}"),
                ..tile("Movie", None, vec![], None)
            })
            .collect();
        let mut ui = Ui::new(
            move |_: &(), env: &Env, cx: &Cx| {
                let k = Kit {
                    cx,
                    env,
                    lk: look(env),
                    art: &art,
                    icons: &icons,
                    hold_mood: false,
                };
                tile_rail(&k, "collection:c", "Sammlung", &tiles, false)
            },
            (),
            w.env,
            w.cx.clone(),
        );
        let _ = ui.frame(0.0);
        assert!(ui.frame_of("collection:c:0").is_some());
        assert!(
            ui.built_items() < 40,
            "{} tiles were built",
            ui.built_items()
        );
        assert!(ui.frame_of("collection:c:1999").is_none());
    }

    /// F-296: the Mac's `CollectionRail` gives its tiles no width (116 x 174), "Ähnliche Titel" has the rails' own (172).
    #[test]
    fn a_collection_rail_has_the_posters_own_width() {
        let w = world(false);
        let k = kit(&w);
        assert_eq!(collection_tile_size(&k), Size::new(116.0, 174.0));
        assert_eq!(tile_size(&k, false), Size::new(172.0, 258.0));
        // The row is as high as its own tiles: picture, 8, the 34 of the caption.
        let row = |size| tile_row_height(&k, size);
        assert!((row(collection_tile_size(&k)) - 216.0).abs() < 0.01);
        assert!((row(tile_size(&k, false)) - 300.0).abs() < 0.01);
        assert!((row(tile_size(&k, true)) - (EXTRA_SIZE.h + 42.0)).abs() < 0.01);
        // The other forms keep one width for every rail.
        let env = Env::new(Size::new(1920.0, 1080.0), 1.0, swiftly_ui::Idiom::Tv);
        let tv = Kit {
            env: &env,
            lk: look(&env),
            ..kit(&w)
        };
        assert_eq!(collection_tile_size(&tv), tile_size(&tv, false));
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
mod watchlist_press_tests {
    use super::*;
    use swiftly_vm::WatchlistState;

    #[test]
    fn a_known_state_is_switched_and_an_unknown_one_left_alone() {
        assert_eq!(watchlist_press(WatchlistState::Loading), None);
        assert_eq!(watchlist_press(WatchlistState::On), Some(false));
        assert_eq!(watchlist_press(WatchlistState::Off), Some(true));
    }

    #[test]
    fn a_press_before_the_server_has_answered_does_nothing() {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::new(env, Cx::deterministic(), Scenario::Loading);
        s.open(0.0);
        for i in 0..=60 {
            let _ = s.frame(f64::from(i) * 16.0);
        }
        assert_eq!(s.vm.actions().watchlist, WatchlistState::Loading);
        let [x, y, w, h] = s.frame_of("favorite").expect("the field");
        s.touch_down(x + w / 2.0, y + h / 2.0, 1_010.0);
        s.touch_up(x + w / 2.0, y + h / 2.0, 1_040.0);
        let _ = s.frame(1_060.0);
        assert_eq!(s.vm.actions().watchlist, WatchlistState::Loading);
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
mod tone_tests {
    use super::*;
    use swiftly_layout::Size;

    #[test]
    fn a_tone_waits_only_when_it_lands_while_the_page_slides() {
        assert!(!holds_tone(true, true), "there at the first build");
        assert!(holds_tone(false, true));
        assert!(!holds_tone(false, false), "the push has settled");
    }

    /// A tone that comes late stands at once: `ImageMood.swift:61` sets it with no animation inside a title page
    /// (`arrivesStill()`, `BrowseViews.swift:183`, `SeriesView.swift:235`).
    #[test]
    fn a_late_tone_is_whole_in_the_first_frame_that_shows_it() {
        const STEP: f64 = 1000.0 / 60.0;
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, swiftly_ui::Idiom::Desktop);
        let mut s = DetailScreen::overlay(env, Cx::deterministic(), Scenario::Ready);
        let _ = s.frame(0.0);
        // The rails were there at the first build, the tone was not.
        s.first_ready = Some((true, false));
        s.open(0.0);
        let mut now = 0.0;
        let (mut held, mut shown) = (0, Vec::new());
        for _ in 0..90 {
            now += STEP;
            let opacities: Vec<f32> = s.frame(now).0.quads().iter().map(|q| q.opacity).collect();
            match s.arrival_alphas().0 {
                0.0 => held += 1,
                1.0 => shown.push(opacities),
                a => panic!("the tone fades: {a}"),
            }
        }
        assert!(held > 0, "it waits while the page opens");
        assert!(shown.len() > 30, "it comes when the page stands");
        // The answer of one frame is drawn by the next.
        assert_eq!(shown[1], shown[shown.len() - 1], "nothing fades after it");
    }
}

#[cfg(test)]
mod person_columns_tests {
    use super::person_columns;

    /// The columns fill the width with 14 between them, never narrower than 84 while two fit, never wider than 110.
    #[test]
    fn columns_fill_the_width_between_their_limits() {
        assert_eq!(person_columns(966.0), (10, 84.0));
        let (n, w) = person_columns(1144.0);
        assert_eq!(n, 11);
        assert!((n as f32 * w + (n - 1) as f32 * 14.0 - 1144.0).abs() < 0.01);
        assert_eq!(person_columns(150.0), (1, 110.0));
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

#[cfg(test)]
mod mood_mesh_tests {
    use super::*;

    /// The colour mesh is one node. It draws what the row of nodes per strip drew, but for the dark lines those had where two
    /// strips meet inside a pixel (F-79): there it is never darker.
    #[test]
    fn the_mood_mesh_is_one_node_with_the_same_pixels() {
        let tones: Vec<f64> = vec![0.6, 0.62, 0.08, 0.1];
        let (since, w) = (HERO_DESKTOP, 1283.0_f32);
        let total = since + swiftly_images::mood::RUN_OUT as f32;
        let per_strip = move |tones: &[f64]| {
            let mesh = swiftly_images::mood::title_mesh(tones, f64::from(since));
            let mut strips = Vec::new();
            for r in 0..mesh.rows - 1 {
                let (ya, yb) = (
                    mesh.points[r * mesh.columns].y * total,
                    mesh.points[(r + 1) * mesh.columns].y * total,
                );
                if yb <= ya {
                    continue;
                }
                let n = ((yb - ya) / 4.0).ceil().max(1.0) as usize;
                for i in 0..n {
                    let (sa, sb) = (
                        ya + (yb - ya) * i as f32 / n as f32,
                        ya + (yb - ya) * (i + 1) as f32 / n as f32,
                    );
                    let f = f64::from(((sa + sb) * 0.5 - ya) / (yb - ya));
                    let mix = |c: usize| {
                        let p = mesh.points[r * mesh.columns + c].color;
                        let q = mesh.points[(r + 1) * mesh.columns + c].color;
                        Color::new(
                            (p.r + (q.r - p.r) * f) as f32,
                            (p.g + (q.g - p.g) * f) as f32,
                            (p.b + (q.b - p.b) * f) as f32,
                            1.0,
                        )
                    };
                    let cells = (0..mesh.columns - 1)
                        .map(|c| {
                            Node::rect(mix(c), 0.0)
                                .paint(Paint::Linear {
                                    gradient: LinearGradient {
                                        start: mix(c),
                                        end: mix(c + 1),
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
            Node::vstack(Align::Start, Some(0.0), strips)
        };
        let picture = |old: bool| {
            let env = Env::new(Size::new(w, total), 1.0, swiftly_ui::Idiom::Desktop);
            let node = tones.clone();
            let view = move |_: &(), _: &Env, _: &Cx| {
                if old {
                    per_strip(&node)
                } else {
                    mood_strips_fine(&node, since, (0.0, total), 0.0, w, |_| 1.0)
                }
            };
            let mut ui = Ui::new(view, (), env, Cx::deterministic());
            let list = ui.frame(0.0);
            let ends: Vec<[f32; 2]> = list
                .quads()
                .iter()
                .map(|q| [q.rect.max_x(), q.rect.max_y()])
                .collect();
            (ends, ui.render(&list, Color::BLACK))
        };
        let ((old_ends, old), (new_ends, new)) = (picture(true), picture(false));
        assert!(
            old_ends.len() > 500,
            "the mesh was drawn: {}",
            old_ends.len()
        );
        // A node per strip has its start colour under the gradient, the mesh needs none.
        assert_eq!(old_ends.len(), 2 * new_ends.len());
        let (mut cut_x, mut cut_y) = (vec![false; old.width], vec![false; old.height]);
        for [x, y] in old_ends {
            for (at, cut) in [(x, &mut cut_x), (y, &mut cut_y)] {
                if (at - at.round()).abs() > 0.001
                    && let Some(cut) = cut.get_mut(at as usize)
                {
                    *cut = true;
                }
            }
        }
        for (y, row_cut) in cut_y.iter().enumerate() {
            for (x, column_cut) in cut_x.iter().enumerate() {
                let (before, after) = (old.pixel(x, y), new.pixel(x, y));
                for (b, a) in before.iter().zip(after) {
                    let step = i16::from(a) - i16::from(*b);
                    // One level: the dither rounds the other way.
                    assert!(step >= -1, "darker at {x},{y}: {before:?} {after:?}");
                    assert!(
                        *row_cut || *column_cut || step <= 1,
                        "changed at {x},{y}: {before:?} {after:?}"
                    );
                }
            }
        }
    }

    /// Hues that change go over without a jump: the first frame is the old mesh, the last one the new mesh, and no frame of the
    /// way is far from the one before.
    #[test]
    fn the_mood_mesh_goes_over_to_new_hues_without_a_jump() {
        let (old, new) = (vec![20.0, 30.0], vec![200.0, 210.0]);
        let rest = |tones: &Vec<f64>| HeadGlow {
            tones: tones.clone(),
            before: None,
        };
        let page = |glow: HeadGlow| {
            Ui::new(
                |g: &HeadGlow, _: &Env, _: &Cx| {
                    mood_strips(g, HERO_DESKTOP, (0.0, 400.0), 0.0, 320.0, |_| 1.0, true)
                },
                glow,
                Env::new(Size::new(320.0, 400.0), 1.0, swiftly_ui::Idiom::Desktop),
                Cx::deterministic(),
            )
        };
        let shot = |ui: &mut Ui<HeadGlow>, now: f64| {
            let list = ui.frame(now);
            ui.render(&list, Color::BLACK)
        };
        let far = |a: &swiftly_render::RgbaImage, b: &swiftly_render::RgbaImage| {
            let mut most = 0_u8;
            for y in (0..400).step_by(7) {
                for x in (0..320).step_by(7) {
                    for (p, q) in a.pixel(x, y).iter().zip(b.pixel(x, y)) {
                        most = most.max(p.abs_diff(q));
                    }
                }
            }
            most
        };
        let (from, to) = (
            shot(&mut page(rest(&old)), 0.0),
            shot(&mut page(rest(&new)), 0.0),
        );
        let whole = far(&from, &to);
        assert!(whole > 20, "the two meshes differ: {whole}");

        let mut ui = page(rest(&old));
        let mut last = shot(&mut ui, 0.0);
        assert!(ui.set_parts(HeadGlow {
            tones: new.clone(),
            before: Some(old.clone()),
        }));
        let mut on_the_way = 0;
        for i in 1..=60 {
            // The page was at rest for five seconds, without a frame, when the title answered.
            let now = shot(&mut ui, 5000.0 + f64::from(i) * 1000.0 / 60.0);
            let step = far(&last, &now);
            assert!(step < whole / 2, "frame {i} jumps by {step} of {whole}");
            on_the_way += usize::from(far(&now, &from) > 2 && far(&now, &to) > 2);
            last = now;
        }
        assert!(on_the_way > 5, "it is seen going over: {on_the_way}");
        assert!(far(&last, &to) <= 1, "it ends at the new hues");
        assert!(!ui.needs_frame(), "and rests there");
    }

    /// F-79: no row of the real mesh is darker than its neighbours, at the scales of the Windows and the Linux picture. The Mac's
    /// page measures 0.35, the page with the lines 2.5.
    #[test]
    fn the_mood_mesh_has_no_dark_rows() {
        let tones: Vec<f64> = vec![0.6, 0.62, 0.08, 0.1];
        let (since, w) = (HERO_DESKTOP, 640.0_f32);
        let total = since + swiftly_images::mood::RUN_OUT as f32;
        for scale in [1.0, 1.5, 1.8] {
            let tones = tones.clone();
            let mut ui = Ui::new(
                move |_: &(), _: &Env, _: &Cx| {
                    mood_strips_fine(&tones, since, (0.0, total), 0.0, w, |_| 1.0)
                },
                (),
                Env::new(Size::new(w, total), scale, swiftly_ui::Idiom::Desktop),
                Cx::deterministic(),
            );
            let list = ui.frame(0.0);
            let img = ui.render(&list, Color::BLACK);
            let means: Vec<f64> = (4..img.height - 4)
                .map(|y| {
                    let sum: u64 = (0..img.width)
                        .flat_map(|x| img.pixel(x, y).into_iter().take(3))
                        .map(u64::from)
                        .sum();
                    sum as f64 / (3 * img.width) as f64
                })
                .collect();
            let line = means
                .windows(3)
                .map(|m| (m[0] + m[2]) / 2.0 - m[1])
                .fold(0.0, f64::max);
            assert!(line < 0.35, "scale {scale}: {line:.2}");
        }
    }
}
