//! The bridge between the image loader and the screens (`NetworkImage` in Swift): resolves an `ImageRef` of a view
//! model tile to a placeholder, a fading-in picture or the error symbol; uploads decoded pictures into a region of
//! the shared image page (the software renderer samples it, the wgpu renderer uploads its dirty rectangle); asks
//! for visible tiles first and cancels what scrolled away; hands out mood-colour hues.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use swiftly_images::decode::{downscale, downscale_to};
use swiftly_images::fixture::FixtureImages;
use swiftly_images::{Decoded, Device, ImageLoader, Priority, Slot, Url, image_key};
use swiftly_layout::Alignment;
use swiftly_net::HttpTransport;
use swiftly_render::{Atlas, DrawList, QuadKind};
use swiftly_ui::icons::Icons;
use swiftly_ui::view::Node;
use swiftly_ui::{Cx, ImageId};
use swiftly_vm::ImageRef;

use crate::title_logo::{Logo, READ_PX};

/// How long a picture takes to fade in (`Shared/Picture.swift`: the length of `motion.select`).
pub const REVEAL_MS: f64 = swiftly_ui::feel::PICTURE_SECONDS * 1000.0;

/// Opacity of a picture `age_ms` after it arrived: the catalogued `Picture` curve, nearly there at once.
pub fn reveal_alpha(age_ms: f64) -> f32 {
    swiftly_motion::catalogue::Id::Picture
        .curve()
        .progress(age_ms / 1000.0)
        .clamp(0.0, 1.0) as f32
}

/// Whether `a` and `b` are one picture at two sizes: the same path and tag (a poster and a backdrop never are).
pub(crate) fn same_source(a: &ImageRef, b: &ImageRef) -> bool {
    let key = |r: &ImageRef| {
        let u = Url::parse(&r.address).ok()?;
        let tag = u
            .query_pairs()
            .find(|(k, _)| k == "tag")
            .map(|(_, v)| v.into_owned());
        Some((u.path().to_owned(), tag))
    };
    matches!((key(a), key(b)), (Some(x), Some(y)) if x == y)
}

/// What a view draws for one picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RemoteSlot {
    /// Nothing yet: the tile background shows (Swift draws nothing while loading).
    Loading,
    /// Decoded and uploaded; `alpha` runs 0 to 1 while it fades in.
    Ready {
        /// The part of the page, already cropped to fill the tile.
        image: ImageId,
        /// Fade-in opacity at the time of the build. Only for decisions of the view (a placeholder under a picture that
        /// is still fading); the picture itself is faded at draw time by the hub.
        alpha: f32,
    },
    /// No address or loading failed: the symbol shows.
    Failed,
}

/// The surface of a picture that is not on its way: on whole device pixels, like the picture on it.
pub(crate) fn still_ground(w: f32, h: f32, radius: f32) -> Node {
    use swiftly_design::tokens_generated::color;
    use swiftly_ui::components::color;
    Node::rect(color(color::SURFACE_CONTROL), radius)
        .pixel_snapped()
        .frame(Some(w), Some(h), Alignment::CENTER)
}

/// Draws a [`RemoteSlot`]: nothing while loading, the picture with its fade, or `symbol` centred.
pub fn remote_node(
    slot: RemoteSlot,
    w: f32,
    h: f32,
    radius: f32,
    symbol: impl FnOnce() -> Node,
) -> Node {
    match slot {
        RemoteSlot::Loading => Node::fixed(w, h),
        // The fade-in is not part of the node: the hub applies it to the picture's quad when the frame is drawn
        // (`ImageHub::sanitize`), so a fading picture costs a repaint and never a rebuild of the page.
        RemoteSlot::Ready { image, .. } => Node::image(image, w, h, radius),
        RemoteSlot::Failed => Node::fixed(w, h).overlay(symbol(), Alignment::CENTER),
    }
}

/// The picture of a profile circle for a slot: nothing but the ground while it loads, the picture fading in when it is
/// ready, and the initial (`letter`) only when there is no picture or loading failed (`ProfileCharacter`: the letter is
/// a fallback, never a base layer, so it never flashes under a picture that is on its way).
pub fn avatar_for_slot(slot: RemoteSlot, size: f32, letter: impl FnOnce() -> Node) -> Node {
    remote_node(slot, size, size, size / 2.0, letter)
}

/// The edge of a user picture (`AppModel.userImageEdge`): one address, one cache entry for every spot.
pub const AVATAR_EDGE: u32 = 480;

/// The user picture at `address` as a `ImageRef`, as the Mac asks for it.
pub fn avatar_ref(address: &str) -> ImageRef {
    ImageRef {
        address: address.to_owned(),
        kind: swiftly_vm::ImageKind::Poster,
        wanted_width: AVATAR_EDGE,
        wanted_height: AVATAR_EDGE,
    }
}

/// A profile circle of `size` points: the picture at `address` through `hub`, else the `letter` (no hub or no address) or
/// the default person picture ([`default_person`]) when the picture could not be loaded.
///
/// Reference is now Catalyst build 61: with the server gone the Mac still shows the picture it had cached (URL cache). A
/// picture address without Jellyfin's `tag` never goes to the disk cache here (`store_key`, pinned byte-identical to the
/// Swift app), so the person picture stands in instead of the initial's disc.
pub fn avatar_node(
    hub: &HubSlot,
    address: Option<&str>,
    size: f32,
    letter: impl FnOnce() -> Node,
) -> Node {
    let hub = hub.borrow().clone();
    match (hub, address) {
        (Some(hub), Some(address)) => {
            let slot = hub.slot(Some(&avatar_ref(address)), size, size, Priority::Visible);
            avatar_for_slot(slot, size, || default_person(size, &hub.icons))
        }
        _ => letter(),
    }
}

/// The default person picture of a profile circle (the user picture a Jellyfin server sends for an account without its
/// own): a blue to violet disc, a skin-toned head and white shoulders, drawn in the circle of `size` points. Proportions and
/// colours measured on the Catalyst build 61 pictures (head 0.40 of the circle at 0.38 from the top, shoulders from 0.60).
pub fn default_person(size: f32, icons: &Icons) -> Node {
    use swiftly_render::Color;
    let rgb = |r: u8, g: u8, b: u8| {
        Color::from_rgba8(u32::from(r) << 24 | u32::from(g) << 16 | u32::from(b) << 8 | 0xFF)
    };
    // The ground of the server's own default picture, measured on the picture the Mac and the online pages show (a plane fit
    // over the circle's box, rms 3 to 6): red grows left to right only (41 to 131), green and blue top to bottom only (green
    // 90 to 130, blue 221 to 161). One gradient cannot follow that (its red and its green/blue axes differ), so the ground is a
    // small picture with those four corner colours; the picture is resampled once to whole device pixels.
    const SIDE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for py in 0..SIDE {
        for px in 0..SIDE {
            let (u, v) = (
                (px as f32 + 0.5) / SIDE as f32,
                (py as f32 + 0.5) / SIDE as f32,
            );
            rgba.extend_from_slice(&[
                (41.0 + 90.0 * u).round() as u8,
                (90.0 + 40.0 * v).round() as u8,
                (221.0 - 60.0 * v).round() as u8,
                255,
            ]);
        }
    }
    let ground = icons.picture("avatar.default.ground", &rgba, SIDE, SIDE, size, size / 2.0);
    let at = |n: Node, x: f32, y: f32| n.padding(crate::home::ins(y, x, 0.0, 0.0));
    let shoulder = size * 0.86;
    let head = size * 0.403;
    let kids = vec![
        ground,
        at(
            Node::rect(rgb(245, 245, 250), shoulder / 2.0).frame(
                Some(shoulder),
                Some(shoulder),
                Alignment::CENTER,
            ),
            (size - shoulder) / 2.0,
            size * 0.603,
        ),
        at(
            Node::rect(rgb(250, 215, 180), head / 2.0).frame(
                Some(head),
                Some(head),
                Alignment::CENTER,
            ),
            (size - head) / 2.0,
            size * 0.383 - head / 2.0,
        ),
    ];
    Node::zstack(Alignment::TOP_LEADING, kids)
        .frame(Some(size), Some(size), Alignment::TOP_LEADING)
        .clipped_rounded(size / 2.0)
}

/// The loader without its transport type.
pub trait Backend {
    /// See `ImageLoader::request`.
    fn request(&self, url: &Url, border: u32, priority: Priority) -> Slot;
    /// See `ImageLoader::known`. A backend that does not know says `Loading` (nothing is asked, nothing shown).
    fn known(&self, _url: &Url) -> Slot {
        Slot::Loading
    }
    /// See `ImageLoader::cancel`.
    fn cancel(&self, url: &Url);
    /// See `ImageLoader::server_back`. A backend that remembers no failures has none to forget.
    fn server_back(&self) -> Vec<String> {
        Vec::new()
    }
    /// See `ImageLoader::poll`.
    fn poll(&self) -> Vec<String>;
    /// See `ImageLoader::tones`.
    fn tones(&self, url: &Url) -> Option<Vec<f64>>;
    /// Blocks until idle (headless goldens).
    fn settle(&self);
}

impl<T: HttpTransport + 'static> Backend for ImageLoader<T> {
    fn request(&self, url: &Url, border: u32, priority: Priority) -> Slot {
        ImageLoader::request(self, url, border, priority)
    }
    fn known(&self, url: &Url) -> Slot {
        ImageLoader::known(self, url)
    }
    fn cancel(&self, url: &Url) {
        ImageLoader::cancel(self, url);
    }
    fn server_back(&self) -> Vec<String> {
        ImageLoader::server_back(self)
    }
    fn poll(&self) -> Vec<String> {
        ImageLoader::poll(self)
    }
    fn tones(&self, url: &Url) -> Option<Vec<f64>> {
        ImageLoader::tones(self, url)
    }
    fn settle(&self) {
        ImageLoader::settle(self);
    }
}

/// One picture in the region, cut to the size of the tile it was made for.
struct Entry {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    /// The exact rectangle handed to views; carries a generation in its sub-texel offset.
    uv: [f32; 4],
    /// View run in which a tile last asked for it; entries of the current run are never evicted.
    epoch: u64,
    /// Order of use for least-recently-used eviction.
    used: u64,
}

/// Where pictures live in the shared page. Bands of equal-ish height, least recently used out first; every
/// handed-out rectangle has a unique generation in its sub-texel offset so a stale one is recognised at draw time.
struct Region {
    x0: u32,
    y0: u32,
    w: u32,
    h: u32,
    page_w: u32,
    page_h: u32,
    entries: HashMap<String, Entry>,
    live: HashMap<[u32; 4], String>,
    clock: u64,
    gen_counter: u32,
}

fn bits(uv: [f32; 4]) -> [u32; 4] {
    uv.map(f32::to_bits)
}

impl Region {
    fn place(&self, w: u32, h: u32) -> Option<(u32, u32)> {
        let mut bands: std::collections::BTreeMap<u32, (u32, Vec<(u32, u32)>)> =
            std::collections::BTreeMap::new();
        for e in self.entries.values() {
            let b = bands.entry(e.y).or_insert((0, Vec::new()));
            b.0 = b.0.max(e.h);
            b.1.push((e.x, e.x + e.w));
        }
        for (y, (bh, spans)) in &mut bands {
            if *bh < h || *bh > h + h / 3 {
                continue;
            }
            spans.sort_unstable();
            let mut cursor = 0;
            for (s, e) in spans.iter() {
                if s - cursor.min(*s) >= w && *s >= cursor + w {
                    return Some((cursor, *y));
                }
                cursor = cursor.max(*e);
            }
            if self.w - cursor.min(self.w) >= w {
                return Some((cursor, *y));
            }
        }
        let mut cursor = 0;
        for (y, (bh, _)) in &bands {
            if *y >= cursor + h {
                return Some((0, cursor));
            }
            cursor = cursor.max(y + bh);
        }
        (self.h >= cursor + h).then_some((0, cursor))
    }

    /// Frees the least recently used entry of an older view run. `false` when everything is in use.
    fn evict(&mut self, epoch: u64) -> bool {
        let victim = self
            .entries
            .iter()
            .filter(|(_, e)| e.epoch < epoch)
            .min_by_key(|(_, e)| e.used)
            .map(|(k, _)| k.clone());
        let Some(k) = victim else { return false };
        if let Some(e) = self.entries.remove(&k) {
            self.live.remove(&bits(e.uv));
        }
        true
    }

    fn next_uv(&mut self, x: u32, y: u32, w: u32, h: u32) -> [f32; 4] {
        self.gen_counter += 1;
        let g = self.gen_counter;
        // Up to 0.4 texel from the left and top edge: 2^20 distinct rectangles per place, invisible when sampled.
        let sx = (g & 1023) as f32 / 1024.0 * 0.4;
        let sy = ((g >> 10) & 1023) as f32 / 1024.0 * 0.4;
        let (pw, ph) = (self.page_w as f32, self.page_h as f32);
        [
            (x as f32 + sx) / pw,
            (y as f32 + sy) / ph,
            (x + w) as f32 / pw,
            (y + h) as f32 / ph,
        ]
    }

    /// Whether `uv` lies in this region's rows.
    fn covers(&self, uv: [f32; 4]) -> bool {
        let ph = self.page_h as f32;
        uv[1] >= self.y0 as f32 / ph - 1e-6 && uv[3] <= (self.y0 + self.h) as f32 / ph + 1e-6
    }
}

/// A picture that is fading in: when it arrived, how long the fade lasts, and the rectangle it is drawn from.
struct Born {
    at: f64,
    fade_ms: f64,
    uv: [f32; 4],
}

impl Born {
    /// Opacity `now`: the catalogued `Picture` curve stretched to this fade's length.
    fn alpha(&self, now: f64) -> f32 {
        reveal_alpha((now - self.at) * REVEAL_MS / self.fade_ms.min(REVEAL_MS))
    }
}

struct State {
    region: Option<Region>,
    waiting: HashSet<String>,
    /// Pictures whose load failed (render scripts: `wait-images` reports them).
    failed: HashSet<String>,
    /// Pictures that arrived and are fading in, by key.
    born: HashMap<String, Born>,
    /// How many fades have ended: the one rebuild a page needs when a placeholder under a faded picture can go.
    fade_ends: u64,
    now: f64,
    arrivals: u64,
    /// The screen whose frame runs (between `open` and `finish`): what is asked for now is asked by it.
    asker: Option<HubOwner>,
    /// Who waits for a picture, by its key: for its arrival, then for the end of its fade. `None` stands for "somebody": asked
    /// outside a screen's frame, so every screen builds again for it.
    wanted: HashMap<String, Vec<Option<HubOwner>>>,
    /// How often each screen must build again for a picture of its own.
    own: Vec<(HubOwner, u64)>,
    /// How often every screen must build again (a picture nobody named, room in the page, a stale rectangle).
    common: u64,
    epoch: u64,
    blocked: bool,
    stale_total: u64,
    touched: Vec<(String, Url)>,
    /// What each screen's last build asked for. Screens share one hub (home under a title page), so a build of one
    /// must never cancel what another screen still shows: that was the title page's backdrop, cancelled by every
    /// rebuild of the page below and never asked for again once the page stood still.
    last: Vec<(HubOwner, Vec<(String, Url)>)>,
    /// The screen that is covered by a page at rest: nothing of it shows but its sidebar. Its builds may use and fill free
    /// room, but never push another screen's pictures out (two screens that evict each other's pictures on every build
    /// left the page in front grey and both of them rebuilding on every frame).
    hidden: Option<HubOwner>,
    /// The view run in progress belongs to the hidden screen.
    building_hidden: bool,
    /// Pictures cut to a tile and uploaded so far (each is a copy and a downscale of the decoded picture).
    cuts: u64,
    /// Time of the last frame in which a tile kept a cut of a slightly other size (a window drag in progress). Once
    /// the sizes have stood still for `SETTLE_MS` the tiles are cut to their exact size once (`exact`).
    reused: Option<f64>,
    /// The next view run cuts exact sizes (the drag has settled).
    exact: bool,
    /// For each unsized address a tile drew: the sized address, the device size it was cut to and its decode border. A
    /// page that opens from that tile finds the same picture again by the address (`ImageHub::peek`).
    shown: HashMap<String, (Url, u32, u32, u32)>,
    /// BlurHash pictures already uploaded, by hash.
    blurs: HashMap<String, ImageId>,
    /// The logos of title pages, cut and measured once; `None` for a picture with nothing in it.
    logos: HashMap<String, Option<Rc<Logo>>>,
    /// Mood hues per BlurHash (the page colour of the first frame), counted once.
    blur_tones: HashMap<String, Vec<f64>>,
}

impl State {
    /// Every screen builds again.
    fn wake_all(&mut self) {
        self.arrivals += 1;
        self.common += 1;
    }

    /// The screens that asked for the picture `key` build again; every screen when it is not known who did.
    fn wake(&mut self, key: &str) {
        match self.wanted.remove(key) {
            Some(who) if who.iter().all(Option::is_some) => {
                for owner in who.into_iter().flatten() {
                    match self.own.iter_mut().find(|(o, _)| o.ptr_eq(&owner)) {
                        Some((_, n)) => *n += 1,
                        None => self.own.push((owner, 1)),
                    }
                }
            }
            _ => self.common += 1,
        }
    }

    /// The screen whose frame runs waits for the picture `key`.
    fn want(&mut self, key: &str) {
        let same = |a: &Option<HubOwner>, b: &Option<HubOwner>| match (a, b) {
            (Some(a), Some(b)) => a.ptr_eq(b),
            (None, None) => true,
            _ => false,
        };
        let who = self.wanted.entry(key.to_owned()).or_default();
        if !who.iter().any(|o| same(o, &self.asker)) {
            who.push(self.asker.clone());
        }
    }
}

/// The screen a build belongs to: its [`HubSlot`], held weakly so a closed screen does not keep anything alive.
pub type HubOwner = std::rc::Weak<RefCell<Option<Rc<ImageHub>>>>;

/// The hub. One per screen set; shares the `Cx` image page.
pub struct ImageHub {
    backend: RefCell<Box<dyn Backend>>,
    cx: Cx,
    scale: Cell<f32>,
    device: Device,
    icons: Icons,
    state: RefCell<State>,
}

/// The slot a screen keeps; empty means "demo art".
pub type HubSlot = Rc<RefCell<Option<Rc<ImageHub>>>>;

/// Per-screen glue so every screen hooks the hub the same way.
pub trait HubSlotExt {
    /// Attaches a hub.
    fn attach(&self, hub: Rc<ImageHub>);
    /// The screen's frame begins; [`finish`](Self::finish) ends it. Pictures asked for in between are this screen's, and only it
    /// builds again when they arrive. A screen that never calls this builds again for every picture of the hub.
    fn open(&self);
    /// Start of a frame: takes finished loads.
    fn frame(&self, now_ms: f64);
    /// See [`ImageHub::server_back`].
    fn server_back(&self);
    /// Value for the screen's `Parts`; changes when a rebuild is needed.
    fn stamp(&self) -> u64;
    /// Start of a view run.
    fn begin_build(&self);
    /// After the frame: cancels what scrolled away and blanks any stale rectangle. Returns stale quads blanked.
    fn finish(&self, list: &mut DrawList) -> usize;
    /// A load or fade is running.
    fn busy(&self) -> bool;
    /// Waits for every load (headless goldens).
    fn settle(&self, now_ms: f64);
}

impl HubSlotExt for HubSlot {
    fn attach(&self, hub: Rc<ImageHub>) {
        *self.borrow_mut() = Some(hub);
    }
    fn open(&self) {
        if let Some(h) = self.borrow().as_ref() {
            h.state.borrow_mut().asker = Some(Rc::downgrade(self));
        }
    }
    fn frame(&self, now_ms: f64) {
        if let Some(h) = self.borrow().as_ref() {
            h.frame(now_ms);
        }
    }
    fn server_back(&self) {
        if let Some(h) = self.borrow().as_ref() {
            h.server_back();
        }
    }
    fn stamp(&self) -> u64 {
        self.borrow()
            .as_ref()
            .map_or(0, |h| h.stamp_for(&Rc::downgrade(self)))
    }
    fn begin_build(&self) {
        let hub = self.borrow().clone();
        if let Some(h) = hub {
            h.begin_build_for(&Rc::downgrade(self));
        }
    }
    fn finish(&self, list: &mut DrawList) -> usize {
        let hub = self.borrow().clone();
        hub.map_or(0, |h| {
            h.after_build(&Rc::downgrade(self));
            h.sanitize(list)
        })
    }
    fn busy(&self) -> bool {
        self.borrow().as_ref().is_some_and(|h| h.busy())
    }
    fn settle(&self, now_ms: f64) {
        let hub = self.borrow().clone();
        if let Some(h) = hub {
            h.settle(now_ms);
        }
    }
}

/// Rows of the shared image page the hub's picture region leaves free for icons and other small images added later.
pub const ICON_RESERVE_ROWS: u32 = 512;

/// Rows of the page the picture region asks for. A 4K window at 1.5x builds about 100 poster tiles (13 columns, 7 rows with
/// the overscan), and every tile of the running build is protected from eviction: 2048 rows held 90 pictures and the rest
/// stayed grey for good. 3072 rows hold 160.
pub const REGION_ROWS: u32 = 3072;

impl ImageHub {
    /// A hub over `backend`, uploading into a region of `cx`'s page (as tall as fits).
    pub fn new(backend: Box<dyn Backend>, cx: &Cx, scale: f32, device: Device) -> Rc<ImageHub> {
        ImageHub::with_region_height(backend, cx, scale, device, REGION_ROWS)
    }

    /// Like [`new`](Self::new) with the wanted region height (tests use a small one to force eviction).
    pub fn with_region_height(
        backend: Box<dyn Backend>,
        cx: &Cx,
        scale: f32,
        device: Device,
        rows: u32,
    ) -> Rc<ImageHub> {
        let page = cx.images.borrow().page.size();
        let mut region = None;
        // The region never takes the whole page: icons, glyphs and animations that appear later (settings rows, the
        // player) are added to the same page and need room (an empty icon column in the real app otherwise).
        // The rows kept at the bottom for the preview and the stills are not free (the reserve was counted from the
        // whole page before, so the hub's region took the rows the icons needed and the first screens drew none).
        let free = cx.images.borrow().shelf_free();
        let mut h = rows.min(free.saturating_sub(ICON_RESERVE_ROWS));
        while h >= 128 {
            let black = vec![0_u8; (page.0 * h * 4) as usize];
            if let Some(id) = cx.add_image(page.0, h, &black) {
                let x0 = (id.uv[0] * page.0 as f32).round() as u32;
                let y0 = (id.uv[1] * page.1 as f32).round() as u32;
                region = Some(Region {
                    x0,
                    y0,
                    w: page.0,
                    h,
                    page_w: page.0,
                    page_h: page.1,
                    entries: HashMap::new(),
                    live: HashMap::new(),
                    clock: 0,
                    gen_counter: 0,
                });
                break;
            }
            // The largest height that still fits (the rows kept for the preview and the stills come off the page).
            h -= 128;
        }
        if trace_images() {
            eprintln!(
                "swiftly-desktop: picture region: {} x {} rows of a {} x {} page",
                region.as_ref().map_or(0, |r| r.w),
                region.as_ref().map_or(0, |r| r.h),
                page.0,
                page.1
            );
        }
        Rc::new(ImageHub {
            backend: RefCell::new(backend),
            cx: cx.clone(),
            scale: Cell::new(scale),
            device,
            icons: Icons::new(cx, scale),
            state: RefCell::new(State {
                region,
                waiting: HashSet::new(),
                failed: HashSet::new(),
                born: HashMap::new(),
                fade_ends: 0,
                now: 0.0,
                arrivals: 1,
                asker: None,
                wanted: HashMap::new(),
                own: Vec::new(),
                common: 1,
                epoch: 1,
                blocked: false,
                stale_total: 0,
                touched: Vec::new(),
                last: Vec::new(),
                hidden: None,
                building_hidden: false,
                cuts: 0,
                reused: None,
                exact: false,
                shown: HashMap::new(),
                blurs: HashMap::new(),
                logos: HashMap::new(),
                blur_tones: HashMap::new(),
            }),
        })
    }

    /// The pixel scale the hub was made for.
    pub fn scale(&self) -> f32 {
        self.scale.get()
    }

    /// Points the hub at another account's loader and forgets every picture of the old one. The hub keeps its rows of
    /// the shared page (a new hub per account would claim new rows each time, and the page is never given back, so the
    /// third account would have no room left and every poster would stay grey).
    pub fn rebind(&self, backend: Box<dyn Backend>) {
        *self.backend.borrow_mut() = backend;
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        if let Some(r) = s.region.as_mut() {
            r.entries.clear();
            r.live.clear();
        }
        s.waiting.clear();
        s.failed.clear();
        s.born.clear();
        s.touched.clear();
        s.last.clear();
        s.blocked = false;
        s.epoch += 1;
        s.wanted.clear();
        s.wake_all();
    }

    /// The hub for the next account or the sign-in: `old` over `backend`, at `scale`. The image page never gives a region
    /// back, so a new hub beside the old one found no rows for its posters, or took those left for the icons (F-394). Only the
    /// first one makes a region.
    pub fn next(
        old: Option<Rc<ImageHub>>,
        backend: Box<dyn Backend>,
        cx: &Cx,
        scale: f32,
        device: Device,
    ) -> Rc<ImageHub> {
        let Some(hub) = old else {
            return ImageHub::new(backend, cx, scale, device);
        };
        hub.rebind(backend);
        hub.scale.set(scale);
        // As for a new hub: the symbols in the picture tiles are drawn at this scale.
        hub.cx.scale.set(scale);
        hub
    }

    /// The demo hub: the fixture image server, no disk cache.
    pub fn fixture(cx: &Cx, scale: f32, device: Device) -> Rc<ImageHub> {
        let loader = ImageLoader::new(Arc::new(FixtureImages), None, device);
        ImageHub::new(Box::new(loader), cx, scale, device)
    }

    /// Takes finished loads and the clock of this frame. Call once per frame before the view is rebuilt.
    pub fn frame(&self, now_ms: f64) {
        let arrived = self.backend.borrow().poll();
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        s.now = now_ms;
        s.arrivals += arrived.len() as u64;
        for key in &arrived {
            s.wake(key);
        }
        let mut faded = Vec::new();
        s.born.retain(|key, b| {
            let fading = now_ms - b.at < b.fade_ms.min(REVEAL_MS);
            if !fading {
                faded.push(key.clone());
            }
            fading
        });
        s.fade_ends += faded.len() as u64;
        for key in &faded {
            s.wake(key);
        }
        // The sizes stood still: rebuild once so the tiles cut their exact size.
        if s.reused.is_some_and(|t| now_ms - t >= SETTLE_MS) {
            s.reused = None;
            s.exact = true;
            s.wake_all();
        }
        // A tile was denied room: once an older entry can go, rebuild so it asks again.
        if s.blocked
            && s.region
                .as_ref()
                .is_some_and(|r| r.entries.values().any(|e| e.epoch < s.epoch))
        {
            s.blocked = false;
            s.wake_all();
        }
    }

    /// The server answers again after a silence (F-355): the pictures that failed meanwhile are asked for once more, so every
    /// screen builds again. Nothing happens when none failed.
    pub fn server_back(&self) {
        let forgotten = self.backend.borrow().server_back();
        if forgotten.is_empty() {
            return;
        }
        let mut s = self.state.borrow_mut();
        for key in &forgotten {
            s.failed.remove(key);
        }
        s.wake_all();
    }

    /// A view run starts: entries asked for from now on belong to it and are safe from eviction until the next run.
    pub fn begin_build(&self) {
        let mut s = self.state.borrow_mut();
        s.epoch += 1;
        s.building_hidden = false;
    }

    /// [`begin_build`](Self::begin_build) for the screen `owner`: a hidden screen's run never evicts.
    pub fn begin_build_for(&self, owner: &HubOwner) {
        let mut s = self.state.borrow_mut();
        s.epoch += 1;
        s.building_hidden = s.hidden.as_ref().is_some_and(|h| h.ptr_eq(owner));
        // Another screen's build inside this frame: whose pictures follow is no longer clear.
        if s.asker.as_ref().is_some_and(|a| !a.ptr_eq(owner)) {
            s.asker = None;
        }
    }

    /// Names the screen a page at rest covers (`None`: none is covered). When it shows again it builds anew, so its
    /// pictures are asked for and placed.
    pub fn set_hidden(&self, owner: Option<HubOwner>) {
        let mut s = self.state.borrow_mut();
        let same = match (&s.hidden, &owner) {
            (Some(a), Some(b)) => a.ptr_eq(b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            s.hidden = owner;
            s.wake_all();
        }
    }

    /// Cancels loads of tiles that were in the last build of `owner` but not in this one (they scrolled away) and that
    /// no other screen's last build shows either. A frame without a rebuild changes nothing.
    pub fn after_build(&self, owner: &HubOwner) {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        s.building_hidden = false;
        s.exact = false;
        s.asker = None;
        s.own.retain(|(o, _)| o.strong_count() > 0);
        if s.touched.is_empty() {
            return;
        }
        let touched = std::mem::take(&mut s.touched);
        let seen: HashSet<&String> = touched.iter().map(|(k, _)| k).collect();
        // Screens that are gone give up their pictures as well.
        let mut gone: Vec<(String, Url)> = Vec::new();
        s.last.retain_mut(|(o, l)| {
            let alive = o.strong_count() > 0;
            if !alive {
                gone.append(l);
            }
            alive
        });
        let at = s.last.iter().position(|(o, _)| o.ptr_eq(owner));
        let mut dropped = at.map_or_else(Vec::new, |i| std::mem::take(&mut s.last[i].1));
        dropped.append(&mut gone);
        match at {
            Some(i) => s.last[i].1 = touched.clone(),
            None => s.last.push((std::rc::Weak::clone(owner), touched.clone())),
        }
        for (k, url) in &dropped {
            let wanted =
                seen.contains(k) || s.last.iter().any(|(_, l)| l.iter().any(|(k2, _)| k2 == k));
            if !wanted && s.waiting.remove(k) {
                s.wanted.remove(k);
                if trace_images() {
                    eprintln!("swiftly-desktop: picture {k}: cancelled, it left the view");
                }
                self.backend.borrow().cancel(url);
            }
        }
    }

    /// Blanks every picture quad of the page region whose rectangle is not a live one (a node that outlived its
    /// entry) and asks for a rebuild. A tile can therefore show its own picture or nothing, never another's.
    /// Returns how many quads were blanked.
    pub fn sanitize(&self, list: &mut DrawList) -> usize {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        let Some(region) = s.region.as_ref() else {
            return 0;
        };
        // The fade-in of the pictures that arrived lately, applied to their quads here: the view is not rebuilt for it.
        let fades: Vec<([u32; 4], f32)> = s
            .born
            .values()
            .map(|b| (bits(b.uv), b.alpha(s.now)))
            .collect();
        let mut stale = 0;
        for q in list.quads_mut() {
            if q.kind != QuadKind::Image {
                continue;
            }
            let at = bits(q.uv);
            if region.covers(q.uv) && !region.live.contains_key(&at) {
                q.color.a = 0.0;
                stale += 1;
            } else if let Some((_, a)) = fades.iter().find(|(b, _)| *b == at) {
                q.color.a *= *a;
            }
        }
        // The layers of a title page's head picture follow the alphas just set.
        list.settle_corner_fades();
        if stale > 0 {
            s.wake_all();
            s.stale_total += stale as u64;
        }
        stale
    }

    /// The cache key of the picture drawn with `uv`, if the rectangle is live (tests).
    pub fn owner_of(&self, uv: [f32; 4]) -> Option<String> {
        let s = self.state.borrow();
        s.region.as_ref()?.live.get(&bits(uv)).cloned()
    }

    /// Whether `uv` is a rectangle of the region at all (tests).
    pub fn in_region(&self, uv: [f32; 4]) -> bool {
        self.state
            .borrow()
            .region
            .as_ref()
            .is_some_and(|r| r.covers(uv))
    }

    /// How many stale quads were ever blanked (tests: must stay 0 when eviction is safe by itself).
    pub fn stale_total(&self) -> u64 {
        self.state.borrow().stale_total
    }

    /// How many pictures were cut to a tile and uploaded so far (tests: a window drag must not cut them again and again).
    pub fn cuts(&self) -> u64 {
        self.state.borrow().cuts
    }

    /// Pictures currently placed (tests).
    pub fn placed(&self) -> usize {
        self.state
            .borrow()
            .region
            .as_ref()
            .map_or(0, |r| r.entries.len())
    }

    /// A number that changes whenever a view must be rebuilt for pictures: a load finished, a rectangle went stale,
    /// or a fade has ended. It does not change while a fade runs: that is painted at draw time (`sanitize`).
    pub fn stamp(&self) -> u64 {
        let s = self.state.borrow();
        (s.arrivals << 32) | (s.fade_ends & 0xffff_ffff)
    }

    /// [`stamp`](Self::stamp) for the screen `owner`: it stays put when only another screen's pictures arrived or finished fading.
    pub fn stamp_for(&self, owner: &HubOwner) -> u64 {
        let s = self.state.borrow();
        let own = s.own.iter().find(|(o, _)| o.ptr_eq(owner));
        s.common + own.map_or(0, |(_, n)| *n)
    }

    /// Whether a fade or a load is in progress (the screen wants more frames).
    pub fn busy(&self) -> bool {
        let s = self.state.borrow();
        !s.born.is_empty() || !s.waiting.is_empty() || s.reused.is_some()
    }

    /// Pictures asked for and not yet loaded, and pictures whose load failed (render scripts: `wait-images`).
    pub fn image_counts(&self) -> (usize, usize) {
        let s = self.state.borrow();
        (s.waiting.len(), s.failed.len())
    }

    /// Waits for every load and applies it. Headless goldens only.
    pub fn settle(&self, now_ms: f64) {
        self.backend.borrow().settle();
        self.frame(now_ms);
    }

    /// Mood-colour hues of a loaded picture (`ImageTone`); `None` until it is loaded.
    ///
    /// The picture is held under the address it was drawn with (`sized_for_device` raises its size), not under the core's
    /// own address: the tone is read from that sized address, else every page's mood colour stayed empty.
    pub fn tones(&self, image: &ImageRef) -> Option<Vec<f64>> {
        let drawn = self
            .state
            .borrow()
            .shown
            .get(&image.address)
            .map(|(url, ..)| url.clone());
        let url = match drawn {
            Some(url) => url,
            None => Url::parse(&image.address).ok()?,
        };
        self.backend.borrow().tones(&url)
    }

    /// Mood-colour hues of a picture from its BlurHash, at once (no download); counted once per hash and remembered.
    /// Empty for a hash that is not valid.
    pub fn tones_of_blur(&self, hash: &str) -> Vec<f64> {
        if let Some(t) = self.state.borrow().blur_tones.get(hash) {
            return t.clone();
        }
        let t = swiftly_images::tone::tones_from_blurhash(hash);
        self.state
            .borrow_mut()
            .blur_tones
            .insert(hash.to_owned(), t.clone());
        t
    }

    /// The surface under a picture: it breathes like every placeholder while the picture is on its way and fades in
    /// (`Picture.cover`: `SwiftlySkeleton`), and is still once the picture stands or will not come. A picture without room
    /// in the page and a hidden page do not breathe: nothing is on its way then. The hub asks for frames while it loads or
    /// fades anyway ([`busy`](Self::busy)) and for a rebuild at the end, so the breath costs none of its own.
    pub fn ground(&self, slot: RemoteSlot, w: f32, h: f32, radius: f32) -> Node {
        let still = still_ground(w, h, radius);
        let comes = match slot {
            RemoteSlot::Loading => true,
            RemoteSlot::Ready { alpha, .. } => alpha < 1.0,
            RemoteSlot::Failed => false,
        };
        let s = self.state.borrow();
        if !comes || s.blocked || s.building_hidden {
            return still;
        }
        // In a box of its own, so the still ground that follows is another node and the breath ends with this one.
        Node::fixed(w, h).overlay(
            still
                .appear_from(1.0, swiftly_ui::feel::PULSE_LOW)
                .opacity(1.0, swiftly_ui::feel::skeleton()),
            Alignment::CENTER,
        )
    }

    /// A finished picture node: the tile ground, then the picture (fading in) or the symbol when it failed.
    pub fn node(&self, image: Option<&ImageRef>, w: f32, h: f32, radius: f32) -> Node {
        self.node_with_symbol(image, w, h, radius, "film-strip")
    }

    /// [`ImageHub::node`] without a symbol: a picture that has not come stays the plain ground (the Mac's `Picture(url:corner:)`
    /// without `symbolText`, e.g. the thumbnails of the Verwaltung lists).
    pub fn node_plain(&self, image: Option<&ImageRef>, w: f32, h: f32, radius: f32) -> Node {
        let slot = self.slot(image, w, h, Priority::Visible);
        let ground = self.ground(slot, w, h, radius);
        ground
            .overlay(
                remote_node(slot, w, h, radius, || Node::fixed(0.0, 0.0)),
                Alignment::CENTER,
            )
            .pixel_snapped()
    }

    /// [`ImageHub::node`] with the symbol `symbol` (an icon name) for a title without a picture.
    pub fn node_with_symbol(
        &self,
        image: Option<&ImageRef>,
        w: f32,
        h: f32,
        radius: f32,
        symbol: &str,
    ) -> Node {
        self.node_with_symbol_sized(image, w, h, radius, symbol, 22.0)
    }

    /// [`ImageHub::node_with_symbol`] with the symbol at `size` pt: the library tiles' `Picture(symbolText:)` draws it at 44
    /// (`characterSize`), the plain `NetworkImage` at 22 (reference is now Catalyst build 61: the "Geladen" tile's film strip is 36 pt).
    pub fn node_with_symbol_sized(
        &self,
        image: Option<&ImageRef>,
        w: f32,
        h: f32,
        radius: f32,
        symbol: &str,
        size: f32,
    ) -> Node {
        use swiftly_design::tokens_generated::color;
        use swiftly_ui::components::color;
        let slot = self.slot(image, w, h, Priority::Visible);
        // The ground, the picture and the border (painted on this node by the caller) share one pixel rectangle.
        let ground = self.ground(slot, w, h, radius);
        ground
            .overlay(
                remote_node(slot, w, h, radius, || {
                    self.icons
                        .node(symbol, size, true, color(color::TEXT_PRIMARY))
                }),
                Alignment::CENTER,
            )
            .pixel_snapped()
    }

    /// [`ImageHub::node`] for a hit without a picture (`ItemImage` with `plate`, `PicturePlate`): where the picture fails or
    /// there is none, a colour surface from the title's hash with the title in the middle instead of the symbol.
    pub fn node_with_plate(
        &self,
        image: Option<&ImageRef>,
        w: f32,
        h: f32,
        radius: f32,
        title: &str,
    ) -> Node {
        let slot = self.slot(image, w, h, Priority::Visible);
        let ground = self.ground(slot, w, h, radius);
        ground
            .overlay(
                remote_node(slot, w, h, radius, || self.plate(w, h, radius, title)),
                Alignment::CENTER,
            )
            .pixel_snapped()
    }

    /// `PicturePlate`: a diagonal gradient of one of eight hues picked by the title's hash (`Theme.profileAudio`), the title
    /// in white 17 / 15 / 13 / 12 / 11 semibold (the largest size whose longest word fits), two lines at most, centred.
    fn plate(&self, w: f32, h: f32, radius: f32, title: &str) -> Node {
        use swiftly_render::{Color, LinearGradient};
        use swiftly_ui::Paint;
        // 0.318 is a colour part, not 1/pi.
        #[allow(clippy::approx_constant)]
        const TONES: [([f32; 3], [f32; 3]); 8] = [
            ([0.000, 0.478, 0.498], [0.000, 0.290, 0.306]),
            ([0.157, 0.431, 0.631], [0.020, 0.255, 0.400]),
            ([0.404, 0.369, 0.631], [0.235, 0.204, 0.404]),
            ([0.553, 0.314, 0.510], [0.341, 0.165, 0.314]),
            ([0.612, 0.302, 0.318], [0.384, 0.157, 0.169]),
            ([0.573, 0.353, 0.106], [0.357, 0.192, 0.000]),
            ([0.431, 0.427, 0.078], [0.255, 0.251, 0.000]),
            ([0.180, 0.478, 0.298], [0.039, 0.290, 0.153]),
        ];
        let digit = title.chars().fold(0_i64, |a, c| {
            a.wrapping_mul(31).wrapping_add(i64::from(c as u32)) % 1_000_003
        });
        let (top, bottom) = TONES[(digit as usize) % TONES.len()];
        let rgb = |c: [f32; 3]| Color::new(c[0], c[1], c[2], 1.0);
        let longest = title
            .split([' ', '\n', '-'])
            .max_by_key(|word| word.chars().count())
            .filter(|word| !word.is_empty())
            .unwrap_or(title);
        let style = |size: f32| swiftly_text::TextStyle::new(size, 600);
        let room = w - 16.0;
        let size = [17.0_f32, 15.0, 13.0, 12.0, 11.0]
            .into_iter()
            .find(|s| {
                self.cx
                    .measure_text(longest, &style(*s), Some(1), swiftly_layout::Proposal::NIL)
                    .w
                    <= room
            })
            .unwrap_or(11.0);
        let words = Node::text(
            &self.cx,
            title,
            &style(size),
            Color::new(1.0, 1.0, 1.0, 1.0),
            Some(2),
            swiftly_text::Align::Center,
        )
        .frame(Some(room), None, Alignment::CENTER);
        // SwiftUI `.topLeading` -> `.bottomTrailing` runs along the real diagonal with isolines square to it (reference is now
        // Catalyst build 61: the red slope of a 150 x 225 plate is -0.087 / -0.131 per pt, h/w apart). The renderer's gradient
        // points live in the unit square, so the end point is the pixel-space projection (w, h) mapped back into it.
        let (w2, h2) = (w * w, h * h);
        let (to_x, to_y) = (
            (w2 + h2) * w2 / (w2 * w2 + h2 * h2),
            (w2 + h2) * h2 / (w2 * w2 + h2 * h2),
        );
        Node::rect(rgb(top), radius)
            .paint(Paint::Linear {
                gradient: LinearGradient {
                    start: rgb(top),
                    end: rgb(bottom),
                    from: [0.0, 0.0],
                    to: [to_x, to_y],
                },
                radius,
            })
            .frame(Some(w), Some(h), Alignment::CENTER)
            .overlay(words, Alignment::CENTER)
    }

    /// The slot for `image` shown at `w x h` points. Starts the load on first sight, uploads on arrival.
    pub fn slot(&self, image: Option<&ImageRef>, w: f32, h: f32, priority: Priority) -> RemoteSlot {
        self.slot_with(image, w, h, priority, REVEAL_MS)
    }

    /// [`ImageHub::slot`] whose fade-in lasts `fade_ms` (0: the picture is there at full opacity when it arrives, for a
    /// picture that replaces its own earlier version).
    pub fn slot_with(
        &self,
        image: Option<&ImageRef>,
        w: f32,
        h: f32,
        priority: Priority,
        fade_ms: f64,
    ) -> RemoteSlot {
        self.slot_inner(image, (w, h), priority, fade_ms, true, None)
    }

    /// [`ImageHub::slot`] for a picture that is shown whole inside `w x h` (`NetworkImage(art: .fit)`, a channel's logo)
    /// instead of being cut to that shape; with the size it is drawn at.
    pub fn slot_fit(
        &self,
        image: Option<&ImageRef>,
        w: f32,
        h: f32,
        priority: Priority,
    ) -> (RemoteSlot, f32, f32) {
        self.slot_fit_with(image, (w, h), priority, REVEAL_MS)
    }

    /// [`ImageHub::slot_fit`] whose fade-in lasts `fade_ms`.
    pub fn slot_fit_with(
        &self,
        image: Option<&ImageRef>,
        (w, h): (f32, f32),
        priority: Priority,
        fade_ms: f64,
    ) -> (RemoteSlot, f32, f32) {
        let drawn = std::cell::Cell::new((w, h));
        let slot = self.slot_inner(image, (w, h), priority, fade_ms, true, Some(&drawn));
        let (w, h) = drawn.get();
        (slot, w, h)
    }

    /// The logo of a title page, at most `max_w` points wide (`TitleMark`): with the size it stands at and, around a dark one, how far
    /// its halo reaches over that size. It is there without a fade.
    pub(crate) fn title_logo(&self, image: &ImageRef, max_w: f32) -> (RemoteSlot, (f32, f32), f32) {
        let none = |slot| (slot, (0.0, 0.0), 0.0);
        let Ok(url) = Url::parse(&image.address) else {
            return none(RemoteSlot::Failed);
        };
        let scale = self.scale.get();
        let px = READ_PX.max((max_w * scale).ceil() as u32);
        let url = sized_for_device(&url, px, px);
        let key = image_key(&url);
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        s.touched.push((key.clone(), url.clone()));
        let known = self.backend.borrow().request(&url, px, Priority::Visible);
        let img = match known {
            Slot::Loading => {
                s.want(&key);
                s.waiting.insert(key);
                return none(RemoteSlot::Loading);
            }
            Slot::Failed(_) => {
                s.waiting.remove(&key);
                s.failed.insert(key);
                return none(RemoteSlot::Failed);
            }
            Slot::Ready(img) => img,
        };
        s.waiting.remove(&key);
        if s.logos.len() >= 40 && !s.logos.contains_key(&key) {
            s.logos.clear();
        }
        let logo = s
            .logos
            .entry(key.clone())
            .or_insert_with(|| Logo::read(&img).map(Rc::new));
        let Some(logo) = logo.clone() else {
            return none(RemoteSlot::Failed);
        };
        let (w, h) = logo.size(max_w);
        let device = |v: f32| (v * scale).round().max(1.0) as u32;
        let (tw, th) = (device(w), device(h));
        let bleed = logo.bleed_px(scale);
        let entry_key = format!("{key}@logo-{tw}x{th}");
        let (pw, ph) = (tw + 2 * bleed, th + 2 * bleed);
        let may_evict = !s.building_hidden;
        let there = (s.region.as_ref()).is_some_and(|r| r.entries.contains_key(&entry_key));
        let made = (!there).then(|| logo.drawn(tw, th, scale));
        let picture = made.as_ref().unwrap_or(&*img);
        let Some(uv) = self.entry_uv(s, &entry_key, picture, pw, ph, may_evict) else {
            s.blocked |= may_evict;
            return none(RemoteSlot::Loading);
        };
        let slot = RemoteSlot::Ready {
            image: ImageId { uv },
            alpha: 1.0,
        };
        let size = (tw as f32 / scale, th as f32 / scale);
        (slot, size, bleed as f32 / scale)
    }

    /// [`ImageHub::slot`] for a tile that must not cause traffic (the rows of an account that is being left): the
    /// picture when the loader holds it, else `Loading` without a request. Nothing is started, nothing waits for it.
    pub fn slot_quiet(
        &self,
        image: Option<&ImageRef>,
        w: f32,
        h: f32,
        priority: Priority,
    ) -> RemoteSlot {
        self.slot_inner(image, (w, h), priority, REVEAL_MS, false, None)
    }

    /// `whole` asks for the picture uncut and receives the size it takes inside `w x h`.
    fn slot_inner(
        &self,
        image: Option<&ImageRef>,
        (w, h): (f32, f32),
        priority: Priority,
        fade_ms: f64,
        ask: bool,
        whole: Option<&std::cell::Cell<(f32, f32)>>,
    ) -> RemoteSlot {
        let Some(image) = image else {
            return RemoteSlot::Failed;
        };
        let Ok(url) = Url::parse(&image.address) else {
            return RemoteSlot::Failed;
        };
        let device_size = |w: f32, h: f32| {
            (
                (w * self.scale.get()).round().max(1.0) as u32,
                (h * self.scale.get()).round().max(1.0) as u32,
            )
        };
        let (tw, th) = device_size(w, h);
        let url = sized_for_device(&url, tw, th);
        let key = image_key(&url);
        let border = decode_border(w, h, tw, th, self.device);
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        s.touched.push((key.clone(), url.clone()));
        let known = if ask {
            self.backend.borrow().request(&url, border, priority)
        } else {
            self.backend.borrow().known(&url)
        };
        if matches!(known, Slot::Loading) {
            s.want(&key);
        }
        match known {
            Slot::Loading if !ask => RemoteSlot::Loading,
            Slot::Loading => {
                if trace_images() && s.waiting.insert(key.clone()) {
                    eprintln!("swiftly-desktop: picture {key}: asked for");
                }
                s.waiting.insert(key);
                RemoteSlot::Loading
            }
            Slot::Failed(_) => {
                s.waiting.remove(&key);
                s.failed.insert(key.clone());
                RemoteSlot::Failed
            }
            Slot::Ready(img) => {
                let (tw, th) = whole.map_or((tw, th), |drawn| {
                    let (w, h) = fit_inside(img.width, img.height, w, h);
                    drawn.set((w, h));
                    device_size(w, h)
                });
                // While a window is dragged a tile changes size by a point or two on every step: it keeps the cut it
                // has (the GPU scales it by a few percent, as the Mac does) and is cut exact once the drag has settled.
                let (tw, th) = self.kept_cut(s, &key, tw, th);
                let entry_key = format!("{key}@{tw}x{th}");
                let may_evict = !s.building_hidden;
                let Some(uv) = self.entry_uv(s, &entry_key, &img, tw, th, may_evict) else {
                    if !may_evict {
                        return RemoteSlot::Loading;
                    }
                    if trace_images() {
                        eprintln!(
                            "swiftly-desktop: picture {entry_key}: no room in the page ({} placed)",
                            s.region.as_ref().map_or(0, |r| r.entries.len())
                        );
                    }
                    s.blocked = true;
                    return RemoteSlot::Loading;
                };
                if s.waiting.remove(&key) && fade_ms > 0.0 {
                    let at = s.now;
                    s.born.insert(key.clone(), Born { at, fade_ms, uv });
                }
                let alpha = if fade_ms <= 0.0 {
                    1.0
                } else {
                    s.born.get(&key).map_or(1.0, |b| {
                        reveal_alpha((s.now - b.at) * REVEAL_MS / fade_ms.min(REVEAL_MS))
                    })
                };
                if alpha < 1.0 {
                    // The end of the fade is this screen's as well (a placeholder under the picture can go then).
                    s.want(&key);
                }
                if s.shown.len() >= 2000 {
                    s.shown.clear();
                }
                s.shown
                    .insert(image.address.clone(), (url.clone(), tw, th, border));
                RemoteSlot::Ready {
                    image: ImageId { uv },
                    alpha,
                }
            }
        }
    }

    /// The picture a tile drew for `image` (the same unsized address), as the tile cut it: its rectangle and the device
    /// size it was cut to. `None` when no tile drew it or it has left the memory. Nothing is asked of the server.
    pub fn peek(&self, image: &ImageRef) -> Option<(ImageId, u32, u32)> {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        let (url, tw, th, border) = s.shown.get(&image.address)?.clone();
        let key = image_key(&url);
        s.touched.push((key.clone(), url.clone()));
        let slot = self
            .backend
            .borrow()
            .request(&url, border, Priority::Visible);
        let Slot::Ready(img) = slot else {
            if matches!(slot, Slot::Loading) {
                s.want(&key);
            }
            return None;
        };
        let may_evict = !s.building_hidden;
        let uv = self.entry_uv(s, &format!("{key}@{tw}x{th}"), &img, tw, th, may_evict)?;
        Some((ImageId { uv }, tw, th))
    }

    /// The BlurHash `hash` as a picture (32 x 18, uploaded once); the picture is soft, so any size can stretch it.
    fn blur_image(&self, hash: &str) -> Option<ImageId> {
        if let Some(id) = self.state.borrow().blurs.get(hash) {
            return Some(*id);
        }
        let d = swiftly_images::blurhash::decode(hash, 32, 18)?;
        let id = self.cx.add_image(d.width, d.height, &d.rgba)?;
        self.state.borrow_mut().blurs.insert(hash.to_owned(), id);
        Some(id)
    }

    /// What stands for a picture that is not there yet, `w x h` points: the picture a tile showed for one of `stand`
    /// (filled to the box like `.fill`, cropped), else the BlurHash, else nothing.
    fn stand_node(&self, stand: &[ImageRef], blur: Option<&str>, w: f32, h: f32) -> Option<Node> {
        for image in stand {
            if let Some((id, tw, th)) = self.peek(image) {
                let aspect = tw as f32 / th.max(1) as f32;
                let (cw, ch) = if w / h.max(1.0) > aspect {
                    (w, w / aspect)
                } else {
                    (h * aspect, h)
                };
                return Some(
                    Node::image(id, cw, ch, 0.0)
                        .frame(Some(w), Some(h), Alignment::CENTER)
                        .clipped(),
                );
            }
        }
        blur.and_then(|hash| self.blur_image(hash))
            .map(|id| Node::image(id, w, h, 0.0))
    }

    /// The head picture of a title page: the tile's picture (or the BlurHash) at once, the sharp `image` over it. A sharp
    /// picture of the same source as the tile's replaces it without a fade; another one fades in like every picture
    /// (`Shared/Picture.swift`, `reveal()`). One that never comes leaves the stand-in or the plain ground: `HeroImage` names no
    /// symbol.
    pub fn hero_node(
        &self,
        image: Option<&ImageRef>,
        stand: &[ImageRef],
        blur: Option<&str>,
        w: f32,
        h: f32,
    ) -> Node {
        let same = image.is_some_and(|i| stand.iter().any(|s| same_source(s, i)));
        let fade = if same { 0.0 } else { REVEAL_MS };
        let slot = image.map(|i| self.slot_with(Some(i), w, h, Priority::Visible, fade));
        let done = matches!(slot, Some(RemoteSlot::Ready { alpha, .. }) if alpha >= 1.0);
        let under = (!done)
            .then(|| self.stand_node(stand, blur, w, h))
            .flatten();
        let mut n = match (under, slot) {
            (Some(under), _) => still_ground(w, h, 0.0).overlay(under, Alignment::CENTER),
            (None, Some(slot)) => self.ground(slot, w, h, 0.0),
            (None, None) => still_ground(w, h, 0.0),
        };
        if let Some(slot) = slot {
            n = n.overlay(
                remote_node(slot, w, h, 0.0, || Node::fixed(0.0, 0.0)),
                Alignment::CENTER,
            );
        }
        n.pixel_snapped()
    }

    /// [`ImageHub::node`] with the BlurHash of the picture under it while it loads (a still of an episode row).
    pub fn node_blur(
        &self,
        image: Option<&ImageRef>,
        blur: Option<&str>,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Node {
        use swiftly_design::tokens_generated::color;
        use swiftly_ui::components::color;
        let slot = self.slot(image, w, h, Priority::Visible);
        // The BlurHash stays under the sharp picture until its fade has finished (as in `hero_node`), so the fade runs over
        // the placeholder, never over the bare ground.
        let under = match slot {
            RemoteSlot::Loading => true,
            RemoteSlot::Ready { alpha, .. } => alpha < 1.0,
            RemoteSlot::Failed => false,
        }
        .then(|| blur.and_then(|hash| self.blur_image(hash)))
        .flatten()
        .map(|id| Node::image(id, w, h, radius));
        let n = match under {
            Some(under) => still_ground(w, h, radius).overlay(under, Alignment::CENTER),
            None => self.ground(slot, w, h, radius),
        };
        n.overlay(
            remote_node(slot, w, h, radius, || {
                self.icons
                    .node("film-strip", 22.0, true, color(color::TEXT_PRIMARY))
            }),
            Alignment::CENTER,
        )
        .pixel_snapped()
    }

    /// The size a tile of `tw x th` device pixels is cut to: its own size, or (during a drag, not while `exact`) the size
    /// of a cut of the same picture it already has, within 20 % and of the same aspect.
    fn kept_cut(&self, s: &mut State, key: &str, tw: u32, th: u32) -> (u32, u32) {
        let Some(region) = s.region.as_ref() else {
            return (tw, th);
        };
        let prefix = format!("{key}@");
        if s.exact || region.entries.contains_key(&format!("{prefix}{tw}x{th}")) {
            return (tw, th);
        }
        let aspect = tw as f32 / th.max(1) as f32;
        let mut best: Option<(f32, u32, u32)> = None;
        for k in region.entries.keys() {
            let Some(size) = k.strip_prefix(&prefix) else {
                continue;
            };
            let Some((w, h)) = size.split_once('x') else {
                continue;
            };
            let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) else {
                continue;
            };
            let ratio = w as f32 / tw as f32;
            let same_aspect = (w as f32 / h.max(1) as f32 / aspect - 1.0).abs() < 0.03;
            if same_aspect && (0.8..=1.25).contains(&ratio) {
                let off = (ratio - 1.0).abs();
                if best.is_none_or(|(o, ..)| off < o) {
                    best = Some((off, w, h));
                }
            }
        }
        match best {
            Some((_, w, h)) => {
                s.reused = Some(s.now);
                (w, h)
            }
            None => (tw, th),
        }
    }

    /// The rectangle of `entry_key`, uploading (and evicting older entries) when it is not there yet.
    fn entry_uv(
        &self,
        s: &mut State,
        entry_key: &str,
        img: &Decoded,
        tw: u32,
        th: u32,
        may_evict: bool,
    ) -> Option<[f32; 4]> {
        let (epoch, now_clock) = (s.epoch, s.region.as_ref().map_or(0, |r| r.clock) + 1);
        let region = s.region.as_mut()?;
        region.clock = now_clock;
        if let Some(e) = region.entries.get_mut(entry_key) {
            e.epoch = epoch;
            e.used = now_clock;
            return Some(e.uv);
        }
        let small = fit_fill(img, tw, th);
        if trace_images() {
            // Source (decoded) size against the device size it is drawn at: a source below the target is stretched.
            eprintln!(
                "swiftly-desktop: picture {entry_key}: source {}x{}, uploaded {}x{}, drawn {tw}x{th}{}",
                img.width,
                img.height,
                small.width,
                small.height,
                if small.width < tw || small.height < th {
                    " (STRETCHED)"
                } else {
                    ""
                }
            );
        }
        let (w, h) = (small.width, small.height);
        if w > region.w || h > region.h {
            return None;
        }
        let at = loop {
            if let Some(at) = region.place(w, h) {
                break at;
            }
            if !may_evict || !region.evict(epoch) {
                return None;
            }
        };
        let (px, py) = (region.x0 + at.0, region.y0 + at.1);
        if !self
            .cx
            .images
            .borrow_mut()
            .page
            .put(px, py, w, h, &small.rgba)
        {
            return None;
        }
        let uv = region.next_uv(px, py, w, h);
        s.cuts += 1;
        region.live.insert(bits(uv), entry_key.to_owned());
        region.entries.insert(
            entry_key.to_owned(),
            Entry {
                x: at.0,
                y: at.1,
                w,
                h,
                uv,
                epoch,
                used: now_clock,
            },
        );
        Some(uv)
    }
}

/// How long tile sizes must stand still before the pictures are cut to the exact size again.
const SETTLE_MS: f64 = 160.0;

/// `SWIFTLY_DESKTOP_TRACE_IMAGES` is set: the hub says what it asks for, cancels and cannot place.
fn trace_images() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("SWIFTLY_DESKTOP_TRACE_IMAGES").is_some())
}

/// The longest edge a picture of the slot (`w x h` points, `tw x th` device pixels) is decoded to. The Mac's rule is
/// 3.2 x the edge in points, held at the device limit (1600): on a 4K window at scale 1.5 that limit is below the pixels
/// of a wide header, so the decoded picture was stretched by the GPU. The device pixels (with the margin the Mac's
/// 3.2 gives at 2x for a picture cut to the slot's aspect) come first, up to the largest size the server is asked for.
pub fn decode_border(w: f32, h: f32, tw: u32, th: u32, device: Device) -> u32 {
    let mac = swiftly_images::border_for(Some(w.max(h)), device);
    let device_edge = (f64::from(tw.max(th)) * 1.6).ceil() as u32;
    mac.max(device_edge.min(ASK_STEPS[ASK_STEPS.len() - 1]))
}

/// Sizes a Jellyfin picture address asks the server for, in steps so a window drag does not ask for a new picture on every
/// pixel of growth.
const ASK_STEPS: [u32; 8] = [360, 640, 960, 1280, 1920, 2560, 3200, 3840];

/// `url` with `maxWidth` / `maxHeight` raised to cover the device pixels the picture is drawn at (`tw x th`). The core asks
/// for sizes in points at 1x (a 1200 wide backdrop); drawn across a 1.5x window that is stretched by the GPU and soft.
/// Never lowers a size and leaves any other address alone.
pub(crate) fn sized_for_device(url: &Url, tw: u32, th: u32) -> Url {
    let raised = |asked: u32, px: u32| {
        if px <= asked {
            asked
        } else {
            ASK_STEPS
                .iter()
                .copied()
                .find(|s| *s >= px)
                .unwrap_or(3840)
                .max(asked)
        }
    };
    let mut changed = false;
    // A box to fill (`fillWidth` + `fillHeight`: profile pictures, Plex's 16:9 boxes) grows as a whole, keeping its aspect.
    let fill: Option<(u32, u32)> = {
        let get = |name: &str| {
            url.query_pairs()
                .find(|(k, _)| k == name)
                .and_then(|(_, v)| v.parse::<u32>().ok())
        };
        let has_min = url.query_pairs().any(|(k, _)| k == "minSize");
        get("fillWidth")
            .zip(get("fillHeight"))
            .or_else(|| has_min.then(|| get("width").zip(get("height"))).flatten())
    };
    let fill_to = fill.and_then(|(fw, fh)| {
        let (kw, kh) = (
            f64::from(tw) / f64::from(fw.max(1)),
            f64::from(th) / f64::from(fh.max(1)),
        );
        let k = kw.max(kh);
        if k <= 1.0 {
            return None;
        }
        let edge = ((f64::from(fw.max(fh)) * k).ceil() as u32).max(1);
        let edge = ASK_STEPS
            .iter()
            .copied()
            .find(|s| *s >= edge)
            .unwrap_or(3840);
        let r = f64::from(edge) / f64::from(fw.max(fh));
        Some((
            (f64::from(fw) * r).round() as u32,
            (f64::from(fh) * r).round() as u32,
        ))
    });
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| {
            let px = match k.as_ref() {
                "maxWidth" | "width" => Some(tw),
                "maxHeight" | "height" => Some(th),
                _ => None,
            };
            if let (Some((nw, nh)), "fillWidth" | "fillHeight" | "width" | "height") =
                (fill_to, k.as_ref())
            {
                changed = true;
                let n = if k == "fillWidth" || k == "width" {
                    nw
                } else {
                    nh
                };
                return (k.into_owned(), n.to_string());
            }
            match (px, v.parse::<u32>()) {
                (Some(px), Ok(asked)) if raised(asked, px) != asked => {
                    changed = true;
                    (k.into_owned(), raised(asked, px).to_string())
                }
                _ => (k.into_owned(), v.into_owned()),
            }
        })
        .collect();
    if !changed {
        return url.clone();
    }
    let mut out = url.clone();
    out.query_pairs_mut().clear().extend_pairs(pairs);
    out
}

/// The size of a `pw x ph` picture shown whole inside `w x h` points (`scaledToFit`).
fn fit_inside(pw: u32, ph: u32, w: f32, h: f32) -> (f32, f32) {
    let (pw, ph) = (pw.max(1) as f32, ph.max(1) as f32);
    let k = (w / pw).min(h / ph);
    (pw * k, ph * k)
}

/// The picture cut to the aspect of a `tw x th` tile (centred, `.fill`) and scaled down to at most that size.
pub(crate) fn fit_fill(img: &Decoded, tw: u32, th: u32) -> Decoded {
    let (w, h) = (img.width as u64, img.height as u64);
    let (tw64, th64) = (u64::from(tw), u64::from(th));
    // Keep the largest centred part with the tile's aspect: compare w * th with h * tw.
    let (cw, ch) = if w * th64 > h * tw64 {
        ((h * tw64 / th64).max(1), h)
    } else {
        (w, (w * th64 / tw64).max(1))
    };
    let (x0, y0) = ((w - cw) / 2, (h - ch) / 2);
    let mut rgba = Vec::with_capacity((cw * ch * 4) as usize);
    for y in 0..ch {
        let start = (((y0 + y) * w + x0) * 4) as usize;
        rgba.extend_from_slice(&img.rgba[start..start + (cw * 4) as usize]);
    }
    let cut = Decoded {
        width: cw as u32,
        height: ch as u32,
        rgba,
    };
    // Exactly the quad's device size when the picture is larger (never up: a smaller picture is stretched by the GPU).
    if cut.width >= tw && cut.height >= th {
        downscale_to(cut, tw, th)
    } else {
        downscale(cut, tw.max(th))
    }
}

#[cfg(test)]
mod avatar_tests {
    use super::*;
    use std::cell::Cell;
    use swiftly_ui::view::Paint;

    fn is_image(n: &Node) -> bool {
        n.paint.iter().any(|p| matches!(p, Paint::Image { .. }))
    }

    #[test]
    fn a_ready_picture_replaces_the_letter_and_fades_in() {
        let called = Cell::new(false);
        let slot = RemoteSlot::Ready {
            image: ImageId {
                uv: [0.0, 0.0, 1.0, 1.0],
            },
            alpha: 0.5,
        };
        let n = avatar_for_slot(slot, 28.0, || {
            called.set(true);
            Node::fixed(1.0, 1.0)
        });
        assert!(is_image(&n), "the node is the picture");
        assert!(!called.get(), "no letter under or over a picture");
        // The fade is painted by the hub at draw time, so the node itself carries the full tint.
        assert!(
            n.paint
                .iter()
                .any(|p| matches!(p, Paint::Image { tint, .. } if (tint.a - 1.0).abs() < 1e-6))
        );
    }

    #[test]
    fn the_letter_shows_only_when_there_is_no_picture() {
        let called = Cell::new(false);
        let _ = avatar_for_slot(RemoteSlot::Loading, 28.0, || {
            called.set(true);
            Node::fixed(1.0, 1.0)
        });
        assert!(!called.get(), "while it loads only the ground shows");
        let _ = avatar_for_slot(RemoteSlot::Failed, 28.0, || {
            called.set(true);
            Node::fixed(1.0, 1.0)
        });
        assert!(
            called.get(),
            "a failed or missing picture falls back to the letter"
        );
    }

    #[test]
    fn without_a_hub_or_an_address_the_letter_is_drawn() {
        let hub: HubSlot = HubSlot::default();
        let called = Cell::new(0);
        let letter = || {
            called.set(called.get() + 1);
            Node::fixed(1.0, 1.0)
        };
        let _ = avatar_node(&hub, Some("https://h/Users/u/Images/Primary"), 28.0, letter);
        let _ = avatar_node(&hub, None, 28.0, letter);
        assert_eq!(called.get(), 2);
    }

    #[test]
    fn the_avatar_ref_is_the_macs_480_edge() {
        let r = avatar_ref("https://h/x");
        assert_eq!((r.wanted_width, r.wanted_height), (480, 480));
    }
}

#[cfg(test)]
mod sized_tests {
    use super::{decode_border, fit_inside, sized_for_device};
    use swiftly_images::{Device, Url};

    /// A wide, a square and a tall logo in the guide's 32 x 24 box: none is cut, each touches the box on one side.
    #[test]
    fn a_logo_is_shown_whole_inside_its_box() {
        assert_eq!(fit_inside(320, 80, 32.0, 24.0), (32.0, 8.0));
        assert_eq!(fit_inside(96, 96, 32.0, 24.0), (24.0, 24.0));
        assert_eq!(fit_inside(48, 96, 32.0, 24.0), (12.0, 24.0));
    }

    #[test]
    fn a_box_to_fill_and_the_plex_scaler_grow_with_the_device_size() {
        // A profile picture box of 480 stays; a 16:9 Plex box grows as a whole to cover a 1920 px slot.
        let avatar =
            Url::parse("http://h/Users/u/Images/Primary?fillWidth=480&fillHeight=480&quality=90")
                .unwrap();
        assert_eq!(sized_for_device(&avatar, 84, 84), avatar);
        let plex = Url::parse("http://h/photo/:/transcode?url=%2Fa&upscale=0&width=640&height=360&quality=90&minSize=1").unwrap();
        let q = sized_for_device(&plex, 1900, 1069)
            .query()
            .unwrap()
            .to_owned();
        assert!(q.contains("width=1920") && q.contains("height=1080"), "{q}");
        let thumb = Url::parse(
            "http://h/photo/:/transcode?url=%2Fa&upscale=0&width=4096&height=360&quality=90",
        )
        .unwrap();
        let q = sized_for_device(&thumb, 300, 450)
            .query()
            .unwrap()
            .to_owned();
        assert!(q.contains("width=4096") && q.contains("height=640"), "{q}");
    }

    #[test]
    fn the_decode_border_covers_the_device_pixels_of_the_slot() {
        // The Mac's limit is 1600; a header across a 4K window at scale 1.5 is 2176 px wide.
        assert!(decode_border(1451.0, 454.0, 2176, 681, Device::Mac) >= 2176);
        assert!(decode_border(1920.0, 600.0, 3840, 1200, Device::Mac) >= 3840);
        // A small tile keeps the Mac's rule.
        assert_eq!(decode_border(150.0, 225.0, 225, 338, Device::Mac), 720);
    }

    #[test]
    fn a_backdrop_asked_at_1200_is_raised_for_a_wide_window_and_a_poster_that_fits_is_left_alone() {
        let back =
            Url::parse("http://h/Items/a/Images/Backdrop?tag=b&maxWidth=1200&quality=90").unwrap();
        assert!(
            sized_for_device(&back, 2176, 681)
                .query()
                .unwrap()
                .contains("maxWidth=2560")
        );
        assert_eq!(sized_for_device(&back, 1000, 300), back);
        let poster =
            Url::parse("http://h/Items/a/Images/Primary?tag=p&maxHeight=360&quality=90").unwrap();
        assert_eq!(sized_for_device(&poster, 225, 338), poster);
        assert!(
            sized_for_device(&poster, 300, 450)
                .query()
                .unwrap()
                .contains("maxHeight=640")
        );
    }
}
