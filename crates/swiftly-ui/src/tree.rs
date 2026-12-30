//! The retained tree: reconciliation by path and key, layout application, lazy windows, hit-testing and painting.

use crate::anim::{Animated, Motion};
use crate::cx::TextSystem;
use crate::interact::{Interact, PressStyle, Tones};
use crate::tuning;
use crate::view::{FadeRole, FocusItem, Gestures, Key, LazyItems, Node, Paint, ScrollSpec};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use swiftly_layout::{Alignment, Axis, Kind, LazyPlan, Placed, Point, Rect, Size};
use swiftly_motion::{ScrollBody, ScrollMetrics};
use swiftly_render::{Color, DrawList};

/// Press tracking of one node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Press {
    Idle,
    /// Touched at `since` ms; `shown` once the feedback is visible; `in_scroll` delays it.
    Armed {
        since: f64,
        shown: bool,
        in_scroll: bool,
    },
}

/// State that survives rebuilds, keyed by the node's path identity.
pub(crate) struct NodeState {
    pub press: Press,
    pub decl_scale: Animated,
    pub decl_opacity: Animated,
    pub decl_dx: Animated,
    pub decl_dy: Animated,
    /// The turn in degrees (`Node::turned`); `None` until the node was turned once.
    pub decl_turn: Option<Animated>,
    /// The animated width and height of a frame wrapper (`Node::animated_frame`).
    pub frame_w: Animated,
    pub frame_h: Animated,
    pub press_scale: Animated,
    pub press_opacity: Animated,
    pub scroll: Option<ScrollBody>,
    pub scroll_pos: f64,
    /// The overlay scroll bar of a vertical scroll view.
    pub bar: crate::scrollbar::Bar,
    /// 0 unfocused, 1 focused (a spring: it may overshoot).
    pub focus_t: Animated,
    /// Scale gained at full focus (`look.scale - 1`).
    pub focus_gain: f64,
    /// 0 pointer away, 1 pointer on the node (or a descendant).
    pub hover_t: Animated,
    /// Scale gained at full hover (`hover_scale - 1`).
    pub hover_gain: f64,
    /// 0 to 1 while a `PressRow` is held.
    pub press_surface: Animated,
    /// 1 while the node is selected (toggle curve).
    pub sel_t: Animated,
    /// 0 to 1: how far the node counts as chosen for the [`Tones`] inside it (`Node::chosen`).
    pub on_t: Animated,
    /// The change of `on_t` that starts with the next frame (`Node::chosen_from_next_frame`).
    pub on_late: Option<(f64, Motion)>,
    /// 1 while the node is held: the pressed tone of the [`Tones`] inside it.
    pub held_t: Animated,
    /// Reduce Motion is on: a press and the pointer change colours, never the size.
    pub reduce: bool,
    /// How this node shows a press.
    pub press_style: PressStyle,
    /// A press changes no size here ([`Node::without_press_scale`]).
    pub press_still: bool,
    /// Greyed out.
    pub disabled: bool,
    /// The way to a new place in the parent (`Node::glides`).
    pub glide: crate::glide::Glide,
    offset_seen: bool,
    frame_seen: bool,
}

impl NodeState {
    fn new(scale: f64, opacity: f64) -> NodeState {
        NodeState {
            press: Press::Idle,
            decl_scale: Animated::new(scale),
            decl_opacity: Animated::new(opacity),
            decl_dx: Animated::new(0.0),
            decl_dy: Animated::new(0.0),
            decl_turn: None,
            frame_w: Animated::new(0.0),
            frame_h: Animated::new(0.0),
            press_scale: Animated::new(1.0),
            press_opacity: Animated::new(1.0),
            scroll: None,
            scroll_pos: 0.0,
            bar: crate::scrollbar::Bar::default(),
            focus_t: Animated::new(0.0),
            focus_gain: 0.0,
            hover_t: Animated::new(0.0),
            hover_gain: 0.0,
            press_surface: Animated::new(0.0),
            sel_t: Animated::new(0.0),
            on_t: Animated::new(0.0),
            on_late: None,
            held_t: Animated::new(0.0),
            reduce: false,
            press_style: PressStyle::Button,
            press_still: false,
            disabled: false,
            glide: crate::glide::Glide::default(),
            offset_seen: false,
            frame_seen: false,
        }
    }
    /// The strongest of hover, keyboard focus, held row and selected, 0 to 1: how far the node's content is lit.
    pub fn highlight(&self) -> f32 {
        self.surface_gain().min(1.0)
    }
    /// How strong the node's surface is: 1 under the pointer, focused or selected, more while a row is held
    /// ([`crate::feel::PRESS_ROW_GAIN`]).
    pub fn surface_gain(&self) -> f32 {
        self.focus_t
            .value()
            .max(self.hover_t.value())
            .max(self.press_surface.value())
            .max(self.sel_t.value())
            .max(0.0) as f32
    }
    /// The alpha of the node's surface whose full strength is `alpha`. A held row of a settings list ends at
    /// [`crate::feel::PRESS_LIST_ROW_ALPHA`], whatever it shows under the pointer.
    pub fn surface_alpha(&self, alpha: f32) -> f32 {
        let lit = alpha * self.surface_gain();
        if self.press_style == PressStyle::ListRow {
            lit.max(crate::feel::PRESS_LIST_ROW_ALPHA * self.press_surface.value() as f32)
        } else {
            lit
        }
    }
    pub fn busy(&self) -> bool {
        self.press != Press::Idle
            || self.decl_scale.is_active()
            || self.decl_opacity.is_active()
            || self.decl_dx.is_active()
            || self.decl_dy.is_active()
            || self.decl_turn.as_ref().is_some_and(Animated::is_active)
            || self.frame_w.is_active()
            || self.frame_h.is_active()
            || self.press_scale.is_active()
            || self.press_opacity.is_active()
            || self.focus_t.is_active()
            || self.hover_t.is_active()
            || self.press_surface.is_active()
            || self.sel_t.is_active()
            || self.glide.is_active()
            || self.on_t.is_active()
            || self.on_late.is_some()
            || self.held_t.is_active()
            || self.scroll.as_ref().is_some_and(|s| s.needs_frames())
    }
    pub fn scale(&self) -> f64 {
        self.decl_scale.value()
            * self.press_scale.value()
            * (1.0 + self.focus_gain * self.focus_t.value())
            * (1.0 + self.hover_gain * self.hover_t.value())
    }
    pub fn opacity(&self) -> f64 {
        let dim = if self.disabled {
            crate::feel::DISABLED_OPACITY
        } else {
            1.0
        };
        self.decl_opacity.value() * self.press_opacity.value() * dim
    }
}

pub(crate) struct LazyRt {
    pub build: LazyItems,
    pub plan: Option<LazyPlan>,
    pub range: Range<usize>,
    pub items: Vec<RNode>,
}

/// A resolved node: identity, behaviour and the frame from the last layout.
pub(crate) struct RNode {
    pub id: u64,
    pub key: Option<Key>,
    pub kind: Kind,
    pub priority: f32,
    pub paint: Vec<Paint>,
    pub gestures: Gestures,
    pub press_feedback: bool,
    /// `Node::on_tap_silent`: a button without feedback, or a surface that only keeps clicks from what lies under it.
    pub quiet_tap: bool,
    pub snap_pixels: bool,
    pub scroll: Option<ScrollSpec>,
    pub clip: bool,
    pub clip_radius: f32,
    pub fade_top_right: bool,
    pub over_window: bool,
    pub scroll_fade: Option<crate::view::ScrollFade>,
    pub rail_end: f32,
    pub children: Vec<RNode>,
    pub frame: Rect,
    pub content: Option<Size>,
    pub hidden: bool,
    pub lazy: Option<LazyRt>,
    pub focus: Option<FocusItem>,
    pub scope: Option<crate::focus::ScopeSpec>,
    pub interact: Interact,
    pub scale_anchor: Option<(f32, f32)>,
    /// Pivot of `Node::turned`.
    pub turn_anchor: (f32, f32),
    pub fade_role: FadeRole,
    pub a11y: Option<Box<crate::a11y::A11yNode>>,
    /// Where the node animates to when it is removed, and how.
    pub exit: Option<(f32, f32)>,
    pub exit_beneath: bool,
    pub exit_motion: Option<Motion>,
    pub exit_offset: Option<(f32, f32)>,
    pub motion: Motion,
    pub glide: Option<Motion>,
    pub with_parent: bool,
    /// The colours the node's paint moves between.
    pub tones: Option<Tones>,
    /// Placed at draw time by a page stack (`nav::NavDrive`): where it sits, how strongly it shows.
    pub drive: Option<std::rc::Rc<dyn crate::drive::DrawDrive>>,
    /// The translation the node rests at (`Node::offset`): drawing glides there, touches meet it there.
    pub rest: (f32, f32),
    /// Something inside rests beside its layout place and may stand outside this node's frame, which does not clip it.
    pub loose: bool,
}

impl RNode {
    /// Where a page stack puts this node right now (no change for a node it does not drive).
    fn driven(&self) -> crate::drive::Driven {
        self.drive
            .as_ref()
            .map_or(crate::drive::Driven::NONE, |d| d.read())
    }
    /// Sideways shift the page stack gives this node at draw time.
    pub fn shift(&self) -> f32 {
        if self.drive.is_some() {
            self.driven().dx
        } else {
            0.0
        }
    }
    /// The frame where the node stands on screen, in its parent: moved by the page stack and by its own offset. Touch,
    /// pointer, focus and the screen reader all meet the node here.
    fn placed(&self) -> Rect {
        Rect::new(
            self.frame.x + self.shift() + self.rest.0,
            self.frame.y + self.rest.1,
            self.frame.w,
            self.frame.h,
        )
    }
    /// Whether `p` (in the parent) can meet the node or something in it.
    fn reaches(&self, p: Point) -> bool {
        self.loose || self.placed().contains(p)
    }
    /// Not part of the screen: laid out as hidden, or parked off screen / transparent by its page stack.
    pub fn skipped(&self) -> bool {
        self.hidden || (self.drive.is_some() && self.driven().skip)
    }
    /// A node that reacts to nothing: its empty area lets touches through to what lies beneath.
    pub fn is_inert(&self) -> bool {
        self.gestures == Gestures::default()
            && !self.press_feedback
            && self.scroll.is_none()
            && self.focus.is_none()
            && self.scope.is_none()
            && !self.interact.tracks_hover()
            && self.interact.cursor.is_none()
            && self.interact.tooltip.is_none()
            && self.interact.secondary.is_none()
    }
}

/// Mutable context of a reconcile or layout pass.
pub(crate) struct Rec<'a> {
    pub states: &'a mut HashMap<u64, NodeState>,
    pub seen: &'a mut HashSet<u64>,
    pub now: f64,
    pub reduce: bool,
    /// The window's height and what floats over its foot ([`crate::Env::foot`]).
    pub window: (f32, f32),
    pub scroll: swiftly_motion::ScrollTuning,
    /// The first build of the tree: `appear_skip_first` nodes do not animate in.
    pub first: bool,
    /// Only the window over a lazy list moved: what it builds now was there before.
    pub scrolling: bool,
    /// The drives of the parts the walk over the lazy lists left out because they did not show.
    pub parked: Vec<std::rc::Rc<dyn crate::drive::DrawDrive>>,
    /// Inside a node without press scale ([`Node::without_press_scale`]).
    pub press_still: bool,
}

fn mix(a: u64, b: u64) -> u64 {
    let mut h = a ^ 0x9E37_79B9_7F4A_7C15;
    h = (h ^ b).wrapping_mul(0x0100_0000_01b3);
    h ^= h >> 29;
    h.wrapping_mul(0xBF58_476D_1CE4_E5B9)
}

fn name_hash(s: &str) -> u64 {
    Key::from(s).0
}

/// Path identity: parent identity, key (or position) and kind.
pub(crate) fn child_id(parent: u64, key: Option<Key>, index: usize, name: &str) -> u64 {
    let k = match key {
        Some(k) => k.0 ^ 0xA5A5_A5A5_0000_0000,
        None => index as u64,
    };
    mix(mix(parent, k), name_hash(name))
}

/// Turns a declarative node into a resolved one, keeping (or creating) the retained state for every id.
pub(crate) fn reconcile(rec: &mut Rec, mut n: Node, id: u64) -> RNode {
    rec.seen.insert(id);
    if n.interact.disabled {
        // A disabled node takes no taps, no focus and no hover.
        n.gestures = Gestures::default();
        n.press_feedback = false;
        n.focus = None;
        n.interact.hover_scale = None;
        n.interact.hover_action = None;
        n.interact.rest_action = None;
        n.interact.secondary = None;
        n.interact.tooltip = None;
        n.interact.hoverable = false;
        n.interact.ring = None;
    }
    let quiet_tap = n.gestures.tap.is_some() && !n.press_feedback && !n.interact.text_box;
    n.press_feedback = n.press_feedback && n.interact.press != PressStyle::None;
    let motion = n.motion.resolved(rec.reduce);
    let chosen = n.interact.chosen;
    let st = rec.states.entry(id).or_insert_with(|| {
        // Under Reduce Motion only the fade remains (the Mac's `expand` is plain `.opacity` then).
        let (s0, o0) = n
            .appear
            .filter(|_| !(rec.first && n.appear_skip_first))
            .map_or((n.scale, n.opacity), |(s, o)| {
                (if rec.reduce { n.scale } else { s }, o)
            });
        let mut st = NodeState::new(f64::from(s0), f64::from(o0));
        // What is chosen when it first appears simply is.
        if chosen.is_some_and(|(on, _)| on) {
            st.on_t = Animated::new(1.0);
        }
        st
    });
    if !st.offset_seen {
        st.offset_seen = true;
        let skip = rec.first && n.appear_skip_first;
        let (ox, oy) = if rec.reduce || skip {
            n.offset
        } else {
            n.appear_offset.unwrap_or(n.offset)
        };
        st.decl_dx = Animated::new(f64::from(ox));
        st.decl_dy = Animated::new(f64::from(oy));
    }
    st.decl_dx
        .set_target(f64::from(n.offset.0), rec.now, motion);
    st.decl_dy
        .set_target(f64::from(n.offset.1), rec.now, motion);
    if let (Some(fm), Kind::Frame { w, h, align }) = (n.frame_motion, &n.kind) {
        let fm = fm.resolved(rec.reduce);
        let (w, h, align) = (*w, *h, *align);
        if !st.frame_seen {
            st.frame_seen = true;
            let from = if rec.reduce || (rec.first && n.appear_skip_first) {
                None
            } else {
                n.frame_appear
            };
            st.frame_w = Animated::new(f64::from(from.and_then(|f| f.0).or(w).unwrap_or(0.0)));
            st.frame_h = Animated::new(f64::from(from.and_then(|f| f.1).or(h).unwrap_or(0.0)));
        }
        if let Some(w) = w {
            st.frame_w.set_target(f64::from(w), rec.now, fm);
        }
        if let Some(h) = h {
            st.frame_h.set_target(f64::from(h), rec.now, fm);
        }
        n.kind = Kind::Frame {
            w: w.map(|_| st.frame_w.value() as f32),
            h: h.map(|_| st.frame_h.value() as f32),
            align,
        };
    }
    st.decl_scale
        .set_target(f64::from(n.scale), rec.now, motion);
    st.decl_opacity
        .set_target(f64::from(n.opacity), rec.now, motion);
    if n.turn.is_some() || st.decl_turn.is_some() {
        let to = f64::from(n.turn.map_or(0.0, |t| t.0));
        st.decl_turn
            .get_or_insert_with(|| Animated::new(to))
            .set_target(to, rec.now, motion);
    }
    st.focus_gain = n
        .focus
        .and_then(|f| f.look)
        .map_or(0.0, |l| f64::from(l.scale) - 1.0);
    st.hover_gain = n
        .interact
        .hover_scale
        .filter(|_| !rec.reduce)
        .map_or(0.0, |s| f64::from(s) - 1.0);
    st.reduce = rec.reduce;
    if let Some((on, m)) = chosen {
        let to = if on { 1.0 } else { 0.0 };
        let m = m.resolved(rec.reduce);
        if n.interact.chosen_late {
            st.on_late = (st.on_t.value() != to).then_some((to, m));
        } else {
            st.on_t.set_target(to, rec.now, m);
        }
    }
    st.press_style = n.interact.press;
    let outer_still = rec.press_still;
    rec.press_still |= n.interact.press_still;
    st.press_still = rec.press_still;
    st.disabled = n.interact.disabled;
    let stands = st.glide.stands();
    let toggle = crate::feel::toggle().resolved(rec.reduce);
    st.sel_t
        .set_target(if n.interact.selected { 1.0 } else { 0.0 }, rec.now, toggle);
    let children: Vec<RNode> = n
        .children
        .into_iter()
        .enumerate()
        .map(|(i, mut c)| {
            if c.with_parent && !stands {
                c.stand_still();
            }
            let cid = child_id(id, c.key, i, c.name);
            reconcile(rec, c, cid)
        })
        .collect();
    rec.press_still = outer_still;
    let loose =
        !n.clip && n.scroll.is_none() && children.iter().any(|c| c.loose || c.rest != (0.0, 0.0));
    RNode {
        id,
        rest: n.offset,
        loose,
        key: n.key,
        kind: n.kind,
        priority: n.priority,
        paint: n.paint,
        gestures: n.gestures,
        press_feedback: n.press_feedback,
        quiet_tap,
        snap_pixels: n.snap_pixels,
        scroll: n.scroll,
        clip: n.clip,
        clip_radius: n.clip_radius,
        fade_top_right: n.fade_top_right,
        over_window: n.over_window,
        scroll_fade: n.scroll_fade,
        rail_end: n.rail_end,
        children,
        frame: Rect::ZERO,
        content: None,
        hidden: false,
        focus: n.focus,
        scope: n.scope,
        interact: n.interact,
        scale_anchor: n.scale_anchor,
        turn_anchor: n.turn.map_or((0.5, 0.5), |t| t.1),
        fade_role: n.fade_role,
        a11y: n.a11y,
        exit: n.exit,
        exit_beneath: n.exit_beneath,
        exit_motion: n.exit_motion,
        exit_offset: n.exit_offset,
        tones: n.tones,
        drive: n.drive,
        motion: n.motion,
        glide: n.glide,
        with_parent: n.with_parent,
        lazy: n.lazy.map(|build| LazyRt {
            build,
            plan: None,
            range: 0..0,
            items: vec![],
        }),
    }
}

/// The layout tree of a resolved subtree.
pub(crate) fn mirror(n: &RNode) -> swiftly_layout::Node {
    let mut l = swiftly_layout::Node::new(n.kind.clone(), n.children.iter().map(mirror).collect());
    l.priority = n.priority;
    l
}

/// How much further a scroll view with `content` in `viewport` goes for what floats over the foot of the `window` (its
/// height, the room taken): only the page itself, as high as the window, and not one that fills it exactly (a status page).
fn foot_room(axis: Axis, content: f64, viewport: f64, window: (f32, f32)) -> f64 {
    let (high, foot) = (f64::from(window.0), f64::from(window.1));
    let page = axis == Axis::Vertical && viewport >= high * 0.9;
    if page && content > viewport - foot && (content - viewport).abs() > 0.5 {
        foot
    } else {
        0.0
    }
}

/// Writes the frames of a layout pass into the tree and updates scroll metrics.
pub(crate) fn apply(n: &mut RNode, p: &Placed, rec: &mut Rec) {
    n.frame = p.frame;
    n.content = p.content;
    n.hidden = p.hidden;
    if let Some(l) = n.lazy.as_mut() {
        l.plan = p.lazy.clone();
    }
    if let (Some(spec), Some(content)) = (n.scroll, p.content) {
        let (c, v) = (
            f64::from(content.along(spec.axis)),
            f64::from(p.frame.size().along(spec.axis)),
        );
        let metrics = ScrollMetrics::new(c + foot_room(spec.axis, c, v, rec.window), v);
        if let Some(st) = rec.states.get_mut(&n.id) {
            match st.scroll.as_mut() {
                Some(b) => b.metrics = metrics,
                None => {
                    let mut body = ScrollBody::new(metrics, 0.0);
                    body.apply_tuning(&rec.scroll);
                    st.scroll = Some(body);
                }
            }
        }
    }
    for (c, pc) in n.children.iter_mut().zip(&p.children) {
        apply(c, pc, rec);
    }
}

/// A window in content coordinates: the part of the content that is on screen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Win {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub y1: f32,
}

/// Builds the items of lazy lists that are near the visible window, keeps those still inside, drops the others.
pub(crate) fn materialize(n: &mut RNode, origin: Point, win: Win, rec: &mut Rec) {
    if n.skipped() {
        if let Some(d) = n.drive.as_ref().filter(|_| !n.hidden) {
            rec.parked.push(std::rc::Rc::clone(d));
        }
        return;
    }
    let at = Point::new(origin.x + n.frame.x + n.shift(), origin.y + n.frame.y);
    let (child_origin, child_win) = match n.scroll {
        Some(spec) => {
            let off = rec.states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
            let (w, h) = (n.frame.w, n.frame.h);
            let win = match spec.axis {
                Axis::Horizontal => Win {
                    x0: off,
                    x1: off + w,
                    y0: 0.0,
                    y1: h,
                },
                Axis::Vertical => Win {
                    x0: 0.0,
                    x1: w,
                    y0: off,
                    y1: off + h,
                },
            };
            (Point::new(0.0, 0.0), win)
        }
        None => (at, win),
    };
    if let Some(axis) = lazy_axis(&n.kind)
        && n.lazy.is_some()
    {
        sync_items(n, axis, at, win, rec);
    }
    for c in &mut n.children {
        materialize(c, child_origin, child_win, rec);
    }
    if let Some(l) = n.lazy.as_mut() {
        for it in &mut l.items {
            materialize(it, at, win, rec);
        }
    }
}

fn lazy_axis(k: &Kind) -> Option<Axis> {
    match k {
        Kind::LazyStack(s) => Some(s.axis),
        Kind::Grid(_) => Some(Axis::Vertical),
        _ => None,
    }
}

fn sync_items(n: &mut RNode, axis: Axis, at: Point, win: Win, rec: &mut Rec) {
    let id = n.id;
    let Some(lazy) = n.lazy.as_mut() else { return };
    let Some(plan) = lazy.plan.clone() else {
        return;
    };
    let (a0, a1) = match axis {
        Axis::Horizontal => (win.x0 - at.x, win.x1 - at.x),
        Axis::Vertical => (win.y0 - at.y, win.y1 - at.y),
    };
    let range = plan.visible(a0 - tuning::LAZY_OVERSCAN_PT, a1 + tuning::LAZY_OVERSCAN_PT);
    if range == lazy.range && lazy.items.len() == range.len() {
        return;
    }
    let start = lazy.range.start;
    let mut old: HashMap<usize, RNode> = std::mem::take(&mut lazy.items)
        .into_iter()
        .enumerate()
        .map(|(k, r)| (start + k, r))
        .collect();
    let mut items = Vec::with_capacity(range.len());
    for i in range.clone() {
        let r = match old.remove(&i) {
            Some(r) => r,
            None => build_item(&lazy.build, &plan, id, i, rec),
        };
        items.push(r);
    }
    for r in old.values() {
        release(r, rec);
    }
    lazy.range = range;
    lazy.items = items;
}

fn build_item(build: &LazyItems, plan: &LazyPlan, lazy_id: u64, i: usize, rec: &mut Rec) -> RNode {
    let mut node = (build.build)(i);
    // A gliding item is known by its key: at another index it is still the same one.
    let id = match node.key.filter(|_| node.glide.is_some()) {
        Some(key) => child_id(lazy_id, Some(key), i, node.name),
        None => mix(lazy_id, 0x1_0000 + i as u64),
    };
    let stands = rec.states.get(&lazy_id).is_some_and(|s| s.glide.stands());
    if node.with_parent && (rec.scrolling || !stands) {
        node.stand_still();
    }
    // The list was reconciled before: what holds for it holds for the row that comes now.
    rec.press_still = rec.states.get(&lazy_id).is_some_and(|s| s.press_still);
    let mut r = reconcile(rec, node, id);
    rec.press_still = false;
    let slot = plan.item_frame(i);
    let placed = swiftly_layout::layout_aligned(&mirror(&r), slot.size(), Alignment::TOP_LEADING);
    apply(&mut r, &placed, rec);
    r.frame = Rect::new(
        slot.x + placed.frame.x,
        slot.y + placed.frame.y,
        placed.frame.w,
        placed.frame.h,
    );
    r
}

/// Drops the retained state of a subtree that left the window, unless something is still moving in it.
fn release(r: &RNode, rec: &mut Rec) {
    if rec.states.get(&r.id).is_some_and(|s| !s.busy()) {
        rec.states.remove(&r.id);
    }
    for c in &r.children {
        release(c, rec);
    }
}

/// One node under a touch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HitEntry {
    pub id: u64,
    pub gestures: Gestures,
    pub press: bool,
    pub scroll: Option<ScrollSpec>,
    pub text_box: bool,
}

fn paint_order(n: &RNode) -> Vec<usize> {
    let c = n.children.len();
    if matches!(n.kind, Kind::Background(_)) && c == 2 {
        vec![1, 0]
    } else {
        (0..c).collect()
    }
}

/// Collects the nodes under `p` (given in the parent's coordinates), root first.
pub(crate) fn hit(
    n: &RNode,
    p: Point,
    states: &HashMap<u64, NodeState>,
    out: &mut Vec<HitEntry>,
) -> bool {
    if n.skipped() || !n.reaches(p) {
        return false;
    }
    let mark = out.len();
    out.push(HitEntry {
        id: n.id,
        gestures: n.gestures,
        press: n.press_feedback,
        scroll: n.scroll,
        text_box: n.interact.text_box,
    });
    let mut local = Point::new(p.x - n.placed().x, p.y - n.placed().y);
    if let Some(spec) = n.scroll {
        let off = states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => local.x += off,
            Axis::Vertical => local.y += off,
        }
    }
    if let Some(l) = &n.lazy {
        for it in l.items.iter().rev() {
            if hit(it, local, states, out) {
                return true;
            }
        }
    }
    for &i in paint_order(n).iter().rev() {
        if hit(&n.children[i], local, states, out) {
            return true;
        }
    }
    if n.is_inert() || !n.placed().contains(p) {
        // Empty space of a container takes nothing: the nodes beneath it (an overlay's catcher) get the touch.
        // Neither does the room beside its frame, where only what rests there was looked for.
        out.truncate(mark);
        return false;
    }
    true
}

/// A node under the pointer that cares about it: hover, cursor, tooltip or secondary click. Root first.
#[derive(Clone, Debug)]
pub(crate) struct PEntry {
    pub id: u64,
    pub interact: Interact,
    /// Frame in window points (scroll offsets applied, animated scale ignored).
    pub rect: Rect,
}

/// Whether the node or anything in it draws a word: such a button already says its name and gets no tooltip.
fn shows_text(n: &RNode) -> bool {
    if n.skipped() {
        return false;
    }
    let own = n.paint.iter().any(|p| {
        matches!(p, Paint::Text { text, .. } | Paint::FocusText { text, .. } if !text.trim().is_empty())
    });
    own || n.children.iter().any(shows_text)
        || n.lazy
            .as_ref()
            .is_some_and(|l| l.items.iter().any(shows_text))
}

/// Collects the pointer-relevant nodes under `p` (in the parent's coordinates); `origin` is where the parent's content
/// starts in window points.
pub(crate) fn pointer_hit(
    n: &RNode,
    p: Point,
    origin: Point,
    states: &HashMap<u64, NodeState>,
    out: &mut Vec<PEntry>,
) -> bool {
    if n.skipped() || !n.reaches(p) {
        return false;
    }
    let rect = n.placed().offset(origin.x, origin.y);
    let mark = out.len();
    let i = &n.interact;
    if i.tracks_hover() || i.cursor.is_some() || i.tooltip.is_some() || i.secondary.is_some() {
        let mut interact = i.clone();
        if interact.tooltip.is_some() && !interact.explains && shows_text(n) {
            interact.tooltip = None;
        }
        out.push(PEntry {
            id: n.id,
            interact,
            rect,
        });
    }
    let mut local = Point::new(p.x - n.placed().x, p.y - n.placed().y);
    let mut child_origin = Point::new(rect.x, rect.y);
    if let Some(spec) = n.scroll {
        let off = states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => {
                local.x += off;
                child_origin.x -= off;
            }
            Axis::Vertical => {
                local.y += off;
                child_origin.y -= off;
            }
        }
    }
    if let Some(l) = &n.lazy {
        for it in l.items.iter().rev() {
            if pointer_hit(it, local, child_origin, states, out) {
                return true;
            }
        }
    }
    for &c in paint_order(n).iter().rev() {
        if pointer_hit(&n.children[c], local, child_origin, states, out) {
            return true;
        }
    }
    if n.is_inert() || !n.placed().contains(p) {
        out.truncate(mark);
        return false;
    }
    true
}

/// `screen = s * layout + t`.
#[derive(Clone, Copy)]
pub(crate) struct Xf {
    pub s: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Xf {
    pub const ID: Xf = Xf {
        s: 1.0,
        tx: 0.0,
        ty: 0.0,
    };
    fn rect(self, r: Rect) -> swiftly_render::Rect {
        swiftly_render::Rect::new(
            r.x * self.s + self.tx,
            r.y * self.s + self.ty,
            r.w * self.s,
            r.h * self.s,
        )
    }
}

thread_local! {
    /// The product of the opacity groups being painted (the draw list's own stack is private). The renderers' glass pass ignores a
    /// quad's group opacity, so a faded-out control kept its dark glass; [`paint_one`] scales the glass by this share instead.
    static GROUP_FADE: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn group_fade() -> f32 {
    GROUP_FADE.with(|f| f.borrow().last().copied().unwrap_or(1.0))
}

/// Painting context of one frame.
pub(crate) struct PaintCx<'a> {
    pub list: &'a mut DrawList,
    pub text: &'a mut TextSystem,
    pub states: &'a HashMap<u64, NodeState>,
    /// The leaving nodes; those with a `place` are drawn by the node they stood in.
    pub ghosts: &'a [Ghost],
    /// How far the nearest node with `Node::chosen` is chosen, and the nearest pressable is held.
    pub on: f32,
    pub held: f32,
    /// How far the pointer is on the nearest node that tracks it.
    pub over: f32,
}

/// Emits the quads of `n` and its children, in painter's order.
pub(crate) fn paint(n: &RNode, origin: Point, xf: Xf, pc: &mut PaintCx, root: bool, fk: f32) {
    if n.skipped() {
        return;
    }
    let r = Rect::new(
        origin.x + n.frame.x + n.shift(),
        origin.y + n.frame.y,
        n.frame.w,
        n.frame.h,
    );
    let st = pc.states.get(&n.id);
    let (sc, op) = st.map_or((1.0_f32, 1.0_f32), |s| {
        (s.scale() as f32, s.opacity() as f32)
    });
    let op = if n.drive.is_some() {
        op * n.driven().opacity
    } else {
        op
    };
    let op = match n.fade_role {
        FadeRole::Plain => op,
        FadeRole::Veil => 1.0 - (1.0 - op.clamp(0.0, 1.0)).powi(2),
    };
    let op = match n.interact.under_pointer {
        Some(true) => op * pc.over,
        Some(false) => op * (1.0 - pc.over),
        None => op,
    };
    if n.interact.under_pointer.is_some() && op < 0.001 {
        return;
    }
    let mut xf2 = xf;
    if (sc - 1.0).abs() > 1e-4 {
        let (ax, ay) = n.scale_anchor.unwrap_or((0.5, 0.5));
        let (cx, cy) = (r.x + r.w * ax, r.y + r.h * ay);
        xf2 = Xf {
            s: xf.s * sc,
            tx: xf.tx + xf.s * cx * (1.0 - sc),
            ty: xf.ty + xf.s * cy * (1.0 - sc),
        };
    }
    if let Some(s) = st {
        let (gx, gy) = s.glide.offset();
        let (dx, dy) = (s.decl_dx.value() as f32 + gx, s.decl_dy.value() as f32 + gy);
        if dx != 0.0 || dy != 0.0 {
            xf2.tx += xf.s * dx;
            xf2.ty += xf.s * dy;
        }
    }
    let screen = xf2.rect(r);
    let turn = st
        .and_then(|s| s.decl_turn.as_ref())
        .map_or(0.0, |t| t.value() as f32);
    // A turned node may reach into the clip from outside.
    let seen = pc.list.clip().intersection(screen);
    if !root && turn == 0.0 && (seen.w <= 0.0 || seen.h <= 0.0) {
        return;
    }
    let first_quad = pc.list.quads().len();
    let front = n.over_window.then(|| pc.list.set_front(true));
    if n.over_window {
        pc.list.hold_window();
    }
    let faded = op < 0.999;
    if faded {
        pc.list.push_opacity(op);
        GROUP_FADE.with(|f| {
            let mut f = f.borrow_mut();
            let share = f.last().copied().unwrap_or(1.0);
            f.push(share * op.clamp(0.0, 1.0));
        });
    }
    if n.clip {
        if n.clip_radius > 0.0 {
            pc.list.push_round_clip(screen, n.clip_radius * xf2.s);
        } else {
            pc.list.push_clip(screen);
        }
    }
    let interactive = n.focus.is_some()
        || n.interact.tracks_hover()
        || n.interact.selected
        || (matches!(
            n.interact.press,
            PressStyle::Row | PressStyle::ListRow | PressStyle::Side
        ) && n.press_feedback);
    let fk = if interactive {
        st.map_or(0.0, |s| s.highlight())
    } else {
        fk
    };
    let outer = (pc.on, pc.held, pc.over);
    if let Some(s) = st {
        if n.interact.tracks_hover() {
            pc.over = s.hover_t.value().clamp(0.0, 1.0) as f32;
        }
        if n.interact.chosen.is_some() {
            pc.on = s.on_t.value().clamp(0.0, 1.0) as f32;
        }
        if n.press_feedback {
            pc.held = s.held_t.value().clamp(0.0, 1.0) as f32;
        }
    }
    if let Some(sf) = n.interact.surface
        && fk > 0.0
    {
        let alpha = if interactive {
            st.map_or(0.0, |s| s.surface_alpha(sf.color.a))
        } else {
            sf.color.a * fk
        };
        let c = Color::new(sf.color.r, sf.color.g, sf.color.b, alpha);
        pc.list.fill(screen, c, sf.radius * xf2.s);
    }
    let look = n.focus.and_then(|f| f.look).zip(st);
    if let Some((look, s)) = look {
        let k = s.focus_t.value().clamp(0.0, 1.0) as f32;
        if k > 0.0 {
            for style in [look.glow, look.shadow].into_iter().flatten() {
                paint_one(&focus_shadow(style, k, look.radius), r, screen, xf2, pc, k);
            }
        }
    }
    // A node that holds a picture's ground and border paints on the picture's own pixels.
    let has_picture = n
        .paint
        .iter()
        .any(|p| matches!(p, Paint::Image { .. } | Paint::FocusImage { .. }));
    let paint_rect = if n.snap_pixels || has_picture {
        pc.list.snapped_picture(screen)
    } else {
        screen
    };
    let tone = n.tones.map(|t| t.at(fk, pc.on, pc.held));
    for p in &n.paint {
        match tone {
            Some(c) => paint_one(&p.recoloured(c), r, paint_rect, xf2, pc, fk),
            None => paint_one(p, r, paint_rect, xf2, pc, fk),
        }
    }
    let mut child_origin = Point::new(r.x, r.y);
    if let (Some(spec), Some(s)) = (n.scroll, st) {
        match spec.axis {
            Axis::Horizontal => child_origin.x -= s.scroll_pos as f32,
            Axis::Vertical => child_origin.y -= s.scroll_pos as f32,
        }
    }
    let ghosts = pc.ghosts;
    // What leaves beneath its successor, drawn before the child at `index` (`None`: after the last one).
    let beneath = |index: Option<usize>, pc: &mut PaintCx| {
        for g in ghosts {
            let here = g.place.is_some_and(|(home, at)| {
                home == n.id && index.map_or(at >= n.children.len(), |i| at == i)
            });
            if here {
                paint_ghost(g, pc);
            }
        }
    };
    if let Some(l) = &n.lazy {
        beneath(None, pc);
        for it in &l.items {
            paint(it, child_origin, xf2, pc, false, fk);
        }
    }
    for i in paint_order(n) {
        beneath(Some(i), pc);
        paint(&n.children[i], child_origin, xf2, pc, false, fk);
    }
    if n.lazy.is_none() {
        beneath(None, pc);
    }
    if n.rail_end > 0.0 {
        let end = screen.x + screen.w;
        pc.list.run_out_right(first_quad, end, n.rail_end * xf2.s);
    }
    // The ring comes after the children: a picture inside the node would otherwise cover it.
    if let (Some(ring), Some(s)) = (n.interact.ring, st) {
        let k = s.focus_t.value().clamp(0.0, 1.0) as f32;
        if k > 0.0 {
            let c = Color::new(ring.color.r, ring.color.g, ring.color.b, ring.color.a * k);
            if ring.fill.is_some() {
                pc.list.fill(screen, c, ring.radius * xf2.s);
            } else {
                pc.list
                    .stroke(screen, c, ring.width * xf2.s, ring.radius * xf2.s);
            }
        }
    }
    if let (Some(spec), Some(s)) = (n.scroll, st)
        && spec.axis == Axis::Vertical
        && let Some(b) = &s.scroll
    {
        let v = Rect::new(screen.x, screen.y, screen.w, screen.h);
        if let Some(f) = n.scroll_fade {
            let (top, bottom) = f.ends(s.scroll_pos, b.metrics.max);
            let h = (f.depth * xf2.s).min(v.h / 2.0);
            let ground = |k: f32| Color::new(f.ground.r, f.ground.g, f.ground.b, f.ground.a * k);
            let bare = f.ground.a <= 0.0;
            if bare && (top > 0.0 || bottom > 0.0) {
                let frame = swiftly_render::Rect::new(v.x, v.y, v.w, v.h);
                pc.list.fade_ends(first_quad, frame, h, (top, bottom));
            }
            if !bare && top > 0.0 {
                let band = swiftly_render::Rect::new(v.x, v.y, v.w, h);
                let stops = [(0.0, ground(top)), (1.0, ground(0.0))];
                pc.list.fill_stops(band, true, &stops, 0.0);
            }
            if !bare && bottom > 0.0 {
                let band = swiftly_render::Rect::new(v.x, v.y + v.h - h, v.w, h);
                let stops = [(0.0, ground(0.0)), (1.0, ground(bottom))];
                pc.list.fill_stops(band, true, &stops, 0.0);
            }
        }
        crate::scrollbar::paint(pc.list, v, s.scroll_pos, b.metrics, &s.bar, xf2.s);
    }
    (pc.on, pc.held, pc.over) = outer;
    if n.fade_top_right {
        pc.list.fade_top_right(first_quad, screen);
    }
    if turn != 0.0 {
        let (ax, ay) = n.turn_anchor;
        let pivot = [screen.x + screen.w * ax, screen.y + screen.h * ay];
        pc.list.turn_from(first_quad, turn.to_radians(), pivot);
    }
    if n.clip {
        pc.list.pop_clip();
    }
    if faded {
        pc.list.pop_opacity();
        GROUP_FADE.with(|f| {
            f.borrow_mut().pop();
        });
    }
    if let Some(before) = front {
        pc.list.set_front(before);
    }
}

/// Screen frames (window points, scroll offsets of the parents applied) of the vertical scroll views in tree order, the
/// built items of lazy lists included.
pub(crate) fn bar_views(
    n: &RNode,
    origin: Point,
    states: &HashMap<u64, NodeState>,
    out: &mut Vec<(u64, Rect)>,
) {
    if n.skipped() {
        return;
    }
    let r = n.placed().offset(origin.x, origin.y);
    let mut child_origin = Point::new(r.x, r.y);
    if let Some(spec) = n.scroll {
        let off = states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => child_origin.x -= off,
            Axis::Vertical => {
                child_origin.y -= off;
                if states
                    .get(&n.id)
                    .and_then(|s| s.scroll.as_ref())
                    .is_some_and(|b| b.metrics.scrollable())
                {
                    out.push((n.id, r));
                }
            }
        }
    }
    let items = n.lazy.iter().flat_map(|l| l.items.iter());
    for c in n.children.iter().chain(items) {
        bar_views(c, child_origin, states, out);
    }
}

/// What the pointer at a point meets first.
pub(crate) enum Top {
    /// The edge strip of this scroll view, with the frame of the view in window points.
    Bar(u64, Rect),
    /// Something else that takes a press.
    Other,
}

/// What lies on top at `p` (in the parent's coordinates, `origin` is where the parent's content starts in window points),
/// by the rules of [`hit`]: a bar under a window, a sheet or a menu is out of reach. A view's bar lies over its own content,
/// the bar of a view inside it over that.
pub(crate) fn top_at(
    n: &RNode,
    p: Point,
    origin: Point,
    states: &HashMap<u64, NodeState>,
) -> Option<Top> {
    if n.skipped() || !n.reaches(p) {
        return None;
    }
    let r = n.placed();
    let mut local = Point::new(p.x - r.x, p.y - r.y);
    let mut inner = Point::new(origin.x + r.x, origin.y + r.y);
    if let Some(spec) = n.scroll {
        let off = states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => {
                local.x += off;
                inner.x -= off;
            }
            Axis::Vertical => {
                local.y += off;
                inner.y -= off;
            }
        }
    }
    let items = n.lazy.iter().flat_map(|l| l.items.iter().rev());
    let order = paint_order(n);
    let top = items
        .chain(order.iter().rev().map(|&i| &n.children[i]))
        .find_map(|c| top_at(c, local, inner, states));
    if let Some(Top::Bar(..)) = top {
        return top;
    }
    let bar = n.scroll.is_some_and(|s| s.axis == Axis::Vertical)
        && r.contains(p)
        && p.x >= r.x + r.w - crate::scrollbar::ZONE
        && r.h >= 2.0 * crate::scrollbar::MIN_THUMB
        && states
            .get(&n.id)
            .and_then(|s| s.scroll.as_ref())
            .is_some_and(|b| b.metrics.scrollable());
    if bar {
        return Some(Top::Bar(n.id, r.offset(origin.x, origin.y)));
    }
    top.or_else(|| (!n.is_inert() && r.contains(p)).then_some(Top::Other))
}

/// The shadow of a focus look with its alpha scaled by the focus amount `k`.
fn focus_shadow(style: swiftly_render::ShadowStyle, k: f32, radius: f32) -> Paint {
    let mut style = style;
    style.color.a *= k;
    Paint::Shadow { style, radius }
}

/// The cells of [`Paint::Cells`] in the node's frame `r`.
fn paint_cells(
    cells: impl Iterator<Item = ([f32; 4], swiftly_render::LinearGradient)>,
    r: Rect,
    xf: Xf,
    pc: &mut PaintCx,
) {
    // Two cells that meet inside a device pixel cover it by a part each and the ground shows through as a dark line
    // (F-79). So a cell reaches one pixel under the next one, which is drawn over it, and lies on nothing but that one: its
    // own start colour below it would show through on the shared pixel, darker or brighter than the row. The edges are not rounded to
    // the grid instead: the window moves a finished page by its strip's height, which is no whole number of pixels.
    let px = 1.0 / (pc.list.scale() * xf.s.max(0.01));
    for ([x, y, w, h], gradient) in cells {
        let opaque = gradient.start.a >= 1.0 && gradient.end.a >= 1.0;
        let under = |end: f32, all: f32| {
            if opaque && end < all - 0.01 { px } else { 0.0 }
        };
        let (wide, high) = (w + under(x + w, r.w), h + under(y + h, r.h));
        let cell = xf.rect(Rect::new(r.x + x, r.y + y, wide, high));
        let seen = pc.list.clip().intersection(cell);
        if seen.w > 0.0 && seen.h > 0.0 {
            let (kx, ky) = (w / wide, h / high);
            let gradient = swiftly_render::LinearGradient {
                from: [gradient.from[0] * kx, gradient.from[1] * ky],
                to: [gradient.to[0] * kx, gradient.to[1] * ky],
                ..gradient
            };
            if !opaque {
                pc.list.fill(cell, gradient.start, 0.0);
            }
            pc.list.fill(cell, gradient, 0.0);
        }
    }
}

fn paint_one(p: &Paint, r: Rect, screen: swiftly_render::Rect, xf: Xf, pc: &mut PaintCx, fk: f32) {
    match p {
        Paint::FocusFill { color, radius } => {
            let c = Color::new(color.r, color.g, color.b, color.a * fk);
            pc.list.fill(screen, c, radius * xf.s);
        }
        Paint::FocusImage {
            image,
            rest,
            focused,
            radius,
        } => {
            let mix = |a: f32, b: f32| a + (b - a) * fk;
            let tint = Color::new(
                mix(rest.r, focused.r),
                mix(rest.g, focused.g),
                mix(rest.b, focused.b),
                mix(rest.a, focused.a),
            );
            pc.list.image(screen, image.uv, tint, radius * xf.s);
        }
        Paint::FocusText {
            text,
            style,
            rest,
            focused,
            lines,
            align,
        } => {
            let mix = |a: f32, b: f32| a + (b - a) * fk;
            let color = Color::new(
                mix(rest.r, focused.r),
                mix(rest.g, focused.g),
                mix(rest.b, focused.b),
                mix(rest.a, focused.a),
            );
            let plain = Paint::Text {
                text: text.clone(),
                style: *style,
                color,
                lines: *lines,
                align: *align,
            };
            paint_one(&plain, r, screen, xf, pc, fk);
        }
        Paint::Fill { color, radius } => pc.list.fill(screen, *color, radius * xf.s),
        Paint::Cells(cells) => paint_cells(cells.iter().copied(), r, xf, pc),
        Paint::CellsTo(from, to) => {
            let on = pc.on;
            let mix = |a: Color, b: Color| {
                let m = |a: f32, b: f32| a + (b - a) * on;
                Color::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
            };
            let mixed = from.iter().zip(to.iter()).map(|((_, a), (at, b))| {
                let gradient = swiftly_render::LinearGradient {
                    start: mix(a.start, b.start),
                    end: mix(a.end, b.end),
                    ..*b
                };
                (*at, gradient)
            });
            paint_cells(mixed, r, xf, pc);
        }
        Paint::Linear { gradient, radius } => pc.list.fill(screen, *gradient, radius * xf.s),
        Paint::Stops {
            stops,
            vertical,
            radius,
        } => pc.list.fill_stops(screen, *vertical, stops, radius * xf.s),
        Paint::Radial {
            center,
            radii,
            stops,
        } => pc.list.radial_stops(
            screen,
            [
                screen.x + center[0] * screen.w,
                screen.y + center[1] * screen.h,
            ],
            [radii[0] * screen.w, radii[1] * screen.h],
            stops,
        ),
        Paint::Blur { blur, tint, radius } => {
            // Inside a faded group the glass fades with it (nothing of it is left once the group is gone).
            let k = group_fade();
            if k < 0.01 {
                return;
            }
            let tint = Color::new(tint.r, tint.g, tint.b, tint.a * k);
            let first = pc.list.quads().len();
            pc.list
                .backdrop_blur(screen, blur * xf.s, tint, radius * xf.s);
            pc.list.share_blur(first, k);
        }
        Paint::BlurSaturated {
            blur,
            saturation,
            tint,
            radius,
        } => {
            let k = group_fade();
            if k < 0.01 {
                return;
            }
            let tint = Color::new(tint.r, tint.g, tint.b, tint.a * k);
            let first = pc.list.quads().len();
            pc.list.backdrop_blur_saturated(
                screen,
                blur * xf.s,
                1.0 + (saturation - 1.0) * k,
                tint,
                radius * xf.s,
            );
            pc.list.share_blur(first, k);
        }
        Paint::Glass {
            blur,
            tint,
            tone,
            radius,
        } => {
            // Every layer fades with its group, down to the bare backdrop; the blur by its share, not by its radius.
            let k = group_fade();
            if k < 0.01 {
                return;
            }
            let to = |v: f32, none: f32| none + (v - none) * k;
            let tone = swiftly_render::GlassTone {
                multiply: to(tone.multiply, 1.0),
                bright_scale: tone.bright_scale * k,
                bright_knee: 0.5 * (1.0 - tone.bright_scale * k),
                cap: tone.cap.map(|c| to(c, 1.0)),
                lift: tone.lift * k,
            };
            let tint = Color::new(tint.r, tint.g, tint.b, tint.a * k);
            let first = pc.list.quads().len();
            pc.list
                .backdrop_glass(screen, blur * xf.s, 1.0, tint, &tone, radius * xf.s);
            pc.list.share_blur(first, k);
        }
        Paint::BlurFade { blur, full, end } => {
            let k = group_fade();
            if k < 0.01 {
                return;
            }
            let first = pc.list.quads().len();
            pc.list.backdrop_blur_fade(screen, blur * xf.s, *full, *end);
            pc.list.share_blur(first, k);
        }
        Paint::Stroke {
            color,
            width,
            radius,
        } => pc.list.stroke(screen, *color, *width, radius * xf.s),
        Paint::Arc {
            color,
            width,
            from,
            to,
        } => pc.list.arc(screen, *color, width * xf.s, *from, *to),
        Paint::TrimStroke {
            color,
            width,
            radius,
            from,
            to,
        } => pc
            .list
            .trimmed_stroke(screen, *color, width * xf.s, radius * xf.s, *from, *to),
        Paint::Here(at) => at.set(Some(pc.list.quads().len())),
        Paint::Lines(lines) => {
            lines.seen.set(true);
            for [x, middle, length] in lines.at.get() {
                let (w, h) = (lines.width * screen.w, (length + lines.width) * screen.h);
                let line = swiftly_render::Rect::new(
                    screen.x + x * screen.w - w / 2.0,
                    screen.y + middle * screen.h - h / 2.0,
                    w,
                    h,
                );
                pc.list.fill(line, lines.color.get(), w / 2.0);
            }
        }
        Paint::Ticket(stage) => stage.paint(pc.list, screen, xf.s),
        Paint::Shadow { style, radius } => {
            let mut s = *style;
            s.dx *= xf.s;
            s.dy *= xf.s;
            s.blur *= xf.s;
            pc.list.shadow(screen, s, radius * xf.s);
        }
        Paint::Image {
            image,
            tint,
            radius,
            dither,
        } => {
            if *dither {
                pc.list
                    .image_dithered(screen, image.uv, *tint, radius * xf.s);
            } else {
                pc.list.image(screen, image.uv, *tint, radius * xf.s);
            }
        }
        Paint::Text {
            text,
            style,
            color,
            lines,
            align,
        } => {
            crate::probe::drew(text);
            let l = pc.text.layout(text, style, Some(r.w + 0.5), *lines, *align);
            let (x, y) = (screen.x, screen.y);
            pc.text.atlas.draw(&l, pc.list, x, y, *color);
        }
    }
}

/// Finds the first node with `key` (paint order, lazy items included).
pub(crate) fn find_key(n: &RNode, key: Key) -> Option<u64> {
    if n.hidden {
        return None;
    }
    if n.key == Some(key) {
        return Some(n.id);
    }
    if let Some(l) = &n.lazy {
        for it in &l.items {
            if let Some(f) = find_key(it, key) {
                return Some(f);
            }
        }
    }
    n.children.iter().find_map(|c| find_key(c, key))
}

/// Whether the node `id` has a node with `key` in it.
pub(crate) fn holds_key(n: &RNode, id: u64, key: Key) -> bool {
    if n.id == id {
        return find_key(n, key).is_some();
    }
    let items = n.lazy.iter().flat_map(|l| l.items.iter());
    items.chain(&n.children).any(|c| holds_key(c, id, key))
}

/// The frame `(x, y, w, h)` in window points of the first node with `key`, scroll offsets included.
pub(crate) fn frame_of_key(
    n: &RNode,
    origin: Point,
    states: &HashMap<u64, NodeState>,
    key: Key,
) -> Option<[f32; 4]> {
    // The versions a `ViewThatFits` did not choose carry the same keys and stand nowhere.
    if n.hidden {
        return None;
    }
    let r = n.placed().offset(origin.x, origin.y);
    if n.key == Some(key) {
        return Some([r.x, r.y, r.w, r.h]);
    }
    let mut child_origin = Point::new(r.x, r.y);
    if let Some(spec) = n.scroll {
        let off = states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => child_origin.x -= off,
            Axis::Vertical => child_origin.y -= off,
        }
    }
    if let Some(l) = &n.lazy
        && let Some(f) = l
            .items
            .iter()
            .find_map(|it| frame_of_key(it, child_origin, states, key))
    {
        return Some(f);
    }
    n.children
        .iter()
        .find_map(|c| frame_of_key(c, child_origin, states, key))
}

/// Scroll nodes in tree order: `(id, spec)`.
pub(crate) fn scroll_nodes(n: &RNode, out: &mut Vec<(u64, ScrollSpec)>) {
    if let Some(s) = n.scroll {
        out.push((n.id, s));
    }
    for c in &n.children {
        scroll_nodes(c, out);
    }
}

/// What the focus engine needs of a node: its frame in screen points and the scroll views around it.
pub(crate) struct FocusNode {
    pub node: u64,
    pub item: Option<FocusItem>,
    pub scope: Option<crate::focus::ScopeSpec>,
    pub rect: Rect,
    pub tap: Option<crate::view::Action>,
    pub long: Option<crate::view::Action>,
    /// The secondary click of the node or of the nearest one around it (a tile's picture has the focus, the tile the menu).
    pub secondary: Option<crate::view::Action>,
    /// Enclosing scroll views, innermost last: node id, axis and viewport in screen points.
    pub scrolls: Vec<(u64, Axis, Rect)>,
    pub parent_scope: Option<crate::focus::FocusId>,
}

/// Collects the focusable nodes and scopes in tree order with screen frames (scroll offsets applied; lazy items
/// included).
pub(crate) fn focus_nodes(
    n: &RNode,
    origin: Point,
    states: &HashMap<u64, NodeState>,
    scrolls: &mut Vec<(u64, Axis, Rect)>,
    scope: Option<crate::focus::FocusId>,
    around: Option<crate::view::Action>,
    out: &mut Vec<FocusNode>,
) {
    if n.skipped() {
        return;
    }
    let secondary = n.interact.secondary.or(around);
    let r = n.placed().offset(origin.x, origin.y);
    let mut inner = scope;
    if let Some(s) = n.scope {
        out.push(FocusNode {
            node: n.id,
            item: None,
            scope: Some(s),
            rect: r,
            tap: None,
            long: None,
            secondary: None,
            scrolls: scrolls.clone(),
            parent_scope: scope,
        });
        inner = Some(s.id);
    }
    if n.focus.is_some() {
        out.push(FocusNode {
            node: n.id,
            item: n.focus,
            scope: None,
            rect: r,
            tap: n.gestures.tap,
            long: n.gestures.long_press,
            secondary,
            scrolls: scrolls.clone(),
            parent_scope: inner,
        });
    }
    let mut child_origin = Point::new(r.x, r.y);
    let pushed = n.scroll.is_some();
    if let Some(spec) = n.scroll {
        let off = states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => child_origin.x -= off,
            Axis::Vertical => child_origin.y -= off,
        }
        scrolls.push((n.id, spec.axis, r));
    }
    if let Some(l) = &n.lazy {
        for it in &l.items {
            focus_nodes(it, child_origin, states, scrolls, inner, secondary, out);
        }
    }
    for c in &n.children {
        focus_nodes(c, child_origin, states, scrolls, inner, secondary, out);
    }
    if pushed {
        scrolls.pop();
    }
}

/// All text a node paints, in tree order (the name of a tile or button that has no explicit label).
fn texts_of(n: &RNode, out: &mut Vec<String>) {
    if n.skipped() {
        return;
    }
    if let Some(a) = &n.a11y {
        if a.role == crate::a11y::Role::Decorative {
            return;
        }
        if !a.label.is_empty() {
            out.push(a.label.clone());
            return;
        }
    }
    for p in &n.paint {
        match p {
            Paint::Text { text, .. } | Paint::FocusText { text, .. } if !text.trim().is_empty() => {
                out.push(text.clone())
            }
            _ => {}
        }
    }
    if let Some(l) = &n.lazy {
        for it in &l.items {
            texts_of(it, out);
        }
    }
    for c in &n.children {
        texts_of(c, out);
    }
}

fn leaf_role(r: crate::a11y::Role) -> bool {
    use crate::a11y::Role as R;
    !matches!(
        r,
        R::Group | R::List | R::TabList | R::Dialog | R::Status | R::Decorative
    )
}

/// What stands in `n`, itself left out. The built items of lazy lists come first, as in [`a11y_nodes`].
fn inside(n: &RNode) -> impl Iterator<Item = &RNode> {
    let items = n.lazy.iter().flat_map(|l| l.items.iter());
    items.chain(&n.children).filter(|c| !c.skipped())
}

/// Whether `n` takes clicks but is no button to a screen reader: a card or a ground that only keeps them from what lies under
/// it. It has controls of its own inside, or nothing at all to see or read but its colour. A silent tap on an icon or a text
/// stays a button, and so does everything that takes focus or was described.
fn catches_clicks(n: &RNode) -> bool {
    n.quiet_tap
        && n.a11y.is_none()
        && n.focus.is_none()
        && n.gestures.long_press.is_none()
        && (inside(n).any(has_control) || !has_content(n))
}

/// Whether `n` or something in it is a control to a screen reader.
fn has_control(n: &RNode) -> bool {
    use crate::a11y::Role;
    match n.a11y.as_deref() {
        Some(a) if a.role == Role::Decorative => return false,
        Some(a) if leaf_role(a.role) => {
            return !matches!(a.role, Role::Text | Role::Heading | Role::Image);
        }
        Some(_) => {}
        None if n.gestures.tap.is_some()
            || n.gestures.long_press.is_some()
            || n.focus.is_some() =>
        {
            return !catches_clicks(n) || inside(n).any(has_control);
        }
        None => {}
    }
    inside(n).any(has_control)
}

/// Whether `n` or something in it shows more than plain surfaces.
fn has_content(n: &RNode) -> bool {
    use crate::a11y::Role;
    match n.a11y.as_deref() {
        Some(a) if a.role == Role::Decorative => return false,
        Some(_) => return true,
        None => {}
    }
    let surface = |p: &Paint| {
        matches!(
            p,
            Paint::Fill { .. }
                | Paint::Linear { .. }
                | Paint::Stops { .. }
                | Paint::Radial { .. }
                | Paint::Blur { .. }
                | Paint::BlurSaturated { .. }
                | Paint::BlurFade { .. }
                | Paint::Glass { .. }
                | Paint::Stroke { .. }
                | Paint::Shadow { .. }
        )
    };
    !n.paint.iter().all(surface) || inside(n).any(has_content)
}

/// Builds the screen-reader nodes of `n` (explicit descriptions where a view gave them; otherwise buttons for
/// everything that takes a tap or focus, surfaces that only catch clicks aside, and static text for the rest) with frames in window points. Plain layout
/// nodes disappear: their children are hoisted into `out`.
pub(crate) fn a11y_nodes(
    n: &RNode,
    origin: Point,
    states: &HashMap<u64, NodeState>,
    focused: Option<crate::focus::FocusId>,
    out: &mut Vec<crate::a11y::A11yNode>,
) {
    use crate::a11y::{A11yNode, Role};
    if n.skipped() {
        return;
    }
    let r = n.placed().offset(origin.x, origin.y);
    let mut child_origin = Point::new(r.x, r.y);
    if let Some(spec) = n.scroll {
        let off = states.get(&n.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => child_origin.x -= off,
            Axis::Vertical => child_origin.y -= off,
        }
    }
    let interactive =
        (n.gestures.tap.is_some() || n.gestures.long_press.is_some() || n.focus.is_some())
            && !catches_clicks(n);
    let mut node = match n.a11y.as_deref() {
        Some(t) if t.role == Role::Decorative => return,
        Some(t) => t.clone(),
        None if interactive => {
            let mut a = A11yNode::new("", Role::Button, "");
            a.merge = true;
            a
        }
        None => {
            let mut text = None;
            for p in &n.paint {
                if let Paint::Text { text: t, .. } | Paint::FocusText { text: t, .. } = p
                    && !t.trim().is_empty()
                {
                    text = Some(t.clone());
                }
            }
            if let Some(t) = text {
                let mut a = A11yNode::new(format!("n{:x}", n.id), Role::Text, t);
                a.id = n.id;
                a.bounds = Some([r.x, r.y, r.w, r.h]);
                out.push(a);
            } else {
                if let Some(l) = &n.lazy {
                    for it in &l.items {
                        a11y_nodes(it, child_origin, states, focused, out);
                    }
                }
                for c in &n.children {
                    a11y_nodes(c, child_origin, states, focused, out);
                }
            }
            return;
        }
    };
    node.id = n.id;
    node.bounds = Some([r.x, r.y, r.w, r.h]);
    node.activatable = n.gestures.tap.is_some();
    node.focused |= n.focus.is_some_and(|f| Some(f.id) == focused);
    if node.key.is_empty() {
        node.key = format!("n{:x}", n.id);
    }
    if node.merge || leaf_role(node.role) {
        if node.label.is_empty() {
            let mut t = Vec::new();
            for p in &n.paint {
                if let Paint::Text { text, .. } | Paint::FocusText { text, .. } = p {
                    t.push(text.clone());
                }
            }
            for c in &n.children {
                texts_of(c, &mut t);
            }
            if let Some(l) = &n.lazy {
                for it in &l.items {
                    texts_of(it, &mut t);
                }
            }
            node.label = t.join(", ");
        }
    } else {
        if let Some(l) = &n.lazy {
            for it in &l.items {
                a11y_nodes(it, child_origin, states, focused, &mut node.children);
            }
        }
        for c in &n.children {
            a11y_nodes(c, child_origin, states, focused, &mut node.children);
        }
    }
    out.push(node);
}

/// Draws a leaving node where its last layout had it.
pub(crate) fn paint_ghost(g: &Ghost, pc: &mut PaintCx) {
    if let Some(clip) = g.clip {
        pc.list.push_clip(clip);
    }
    paint(&g.node, g.origin, Xf::ID, pc, false, 0.0);
    if g.clip.is_some() {
        pc.list.pop_clip();
    }
}

/// A node that left the tree and plays its exit transition (`Node::exit_to`) before it disappears. It keeps the frames of
/// its last layout and is drawn over the rest, or at its `place`; taps, focus and hover no longer reach it.
pub(crate) struct Ghost {
    pub node: RNode,
    /// Window position of the parent's content origin (where `node.frame` is relative to).
    pub origin: Point,
    /// What the views around it cut it to (window points): it leaves inside its list, not over the page around it.
    pub clip: Option<swiftly_render::Rect>,
    /// It leaves out of a layer over the window.
    pub front: bool,
    /// `Node::exit_beneath`: the nearest node around it that is still there, and the child index it had in there.
    pub place: Option<(u64, usize)>,
}

/// Moves every node with an exit transition that is not in `seen` out of `old` (the previous tree). Nodes inside an
/// extracted node are not looked at. `clip` is what the views around `old` cut it to.
pub(crate) fn extract_exits(
    old: &mut RNode,
    origin: Point,
    (clip, front): (Option<swiftly_render::Rect>, bool),
    place: Option<(u64, usize)>,
    states: &HashMap<u64, NodeState>,
    seen: &HashSet<u64>,
    out: &mut Vec<Ghost>,
) {
    let mut child_origin = Point::new(origin.x + old.frame.x, origin.y + old.frame.y);
    let clip = if old.clip {
        let own =
            swiftly_render::Rect::new(child_origin.x, child_origin.y, old.frame.w, old.frame.h);
        Some(clip.map_or(own, |c| c.intersection(own)))
    } else {
        clip
    };
    let front = front || old.over_window;
    let stays = seen.contains(&old.id);
    let leaves = |c: &RNode| c.exit.is_some() && !seen.contains(&c.id) && (stays || !c.with_parent);
    if let Some(spec) = old.scroll {
        let off = states.get(&old.id).map_or(0.0, |s| s.scroll_pos as f32);
        match spec.axis {
            Axis::Horizontal => child_origin.x -= off,
            Axis::Vertical => child_origin.y -= off,
        }
    }
    // A child that leaves beneath keeps its place in the nearest node that stays: in `old`, else where `old` itself stood.
    let id = old.id;
    let place_of = |i: usize| if stays { Some((id, i)) } else { place };
    let mut i = 0;
    // The index in the tree as it was: `i` falls behind with every node taken out.
    let mut at = 0;
    while i < old.children.len() {
        if leaves(&old.children[i]) {
            out.push(Ghost {
                place: place_of(at).filter(|_| old.children[i].exit_beneath),
                front: front || old.children[i].over_window,
                node: old.children.remove(i),
                origin: child_origin,
                clip,
            });
        } else {
            let c = &mut old.children[i];
            extract_exits(
                c,
                child_origin,
                (clip, front),
                place_of(at),
                states,
                seen,
                out,
            );
            i += 1;
        }
        at += 1;
    }
    if let Some(l) = old.lazy.as_mut() {
        for mut it in std::mem::take(&mut l.items) {
            if leaves(&it) {
                out.push(Ghost {
                    place: place_of(usize::MAX).filter(|_| it.exit_beneath),
                    front: front || it.over_window,
                    node: it,
                    origin: child_origin,
                    clip,
                });
            } else {
                extract_exits(
                    &mut it,
                    child_origin,
                    (clip, front),
                    place_of(usize::MAX),
                    states,
                    seen,
                    out,
                );
            }
        }
    }
}

/// Every node id in the subtree of `n`.
pub(crate) fn collect_ids(n: &RNode, out: &mut HashSet<u64>) {
    out.insert(n.id);
    for c in &n.children {
        collect_ids(c, out);
    }
    if let Some(l) = &n.lazy {
        for it in &l.items {
            collect_ids(it, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A held row of a settings list shows two layers of the pointer's surface, whether it shows one or two of them under
    /// the pointer; any other row gets stronger from what it shows.
    #[test]
    fn a_held_list_row_ends_at_two_layers() {
        let two = crate::feel::PRESS_LIST_ROW_ALPHA;
        assert!((two - 0.1164).abs() < 1e-6);
        let mut row = NodeState::new(1.0, 1.0);
        row.press_style = PressStyle::ListRow;
        row.hover_t = Animated::new(1.0);
        assert_eq!(row.surface_alpha(0.06), 0.06);
        row.press_surface = Animated::new(1.0);
        assert_eq!(row.surface_alpha(0.06), two);
        assert_eq!(row.surface_alpha(two), two);
        row.press_style = PressStyle::Row;
        row.press_surface = Animated::new(crate::feel::PRESS_ROW_GAIN);
        assert!((row.surface_alpha(0.06) - 0.096).abs() < 1e-6);
    }
}
