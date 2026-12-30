//! Motion and geometry of the next-episode card of the desktop player (`EpisodeCardsView.swift`, `EpisodesCard.swift`,
//! `PlayerNextCard.swift`): a glass card with the still, two lines and two pills. The still grows from its place in the
//! card to the whole picture when the next episode starts and fades away over its first picture.
//!
//! The Swift card moves on critically damped springs: appearing (omega 9, after a 0.12 s delay), leaving (omega 12) and
//! zooming (omega 10), all from the state they find. Every value is a pure function of the time since its start, so the
//! screen only keeps the start times. Under Reduce Motion everything runs over `reducedFade` and the card neither scales
//! nor moves.

use std::sync::{Arc, Mutex, PoisonError};
use swiftly_layout::Rect;
use swiftly_motion::catalogue::Id;
use swiftly_rules::episodes_card as rule;
use swiftly_ui::{Cx, ImageId, ImageSlot};

/// Movement below this (points) is a click (`DragGesture(minimumDistance: 12)`).
pub const CLICK_SLOP: f32 = 12.0;
/// Width of the card (`playerNextWidth`), where the window has the room.
pub const WIDTH: f32 = 340.0;
/// Corner radius of the card (`playerNextRadius`).
pub const CORNER: f32 = 24.0;
/// Space around and between the card's rows (`playerNextPad`).
pub const PAD: f32 = 12.0;
/// The still in the card (`playerNextThumbWidth`, `playerNextThumbHeight`, `playerNextThumbRadius`).
pub const THUMB_W: f32 = 96.0;
/// See [`THUMB_W`].
pub const THUMB_H: f32 = 54.0;
/// See [`THUMB_W`].
pub const THUMB_CORNER: f32 = 12.0;
/// Height of the two pills (`SwiftlyPlayerTheme.pillHeight`).
pub const PILL_H: f32 = 40.0;
/// Height of the card (`SwiftlyPlayerNextCard.height`).
pub const HEIGHT: f32 = PAD * 3.0 + THUMB_H + PILL_H;
/// Points between the card and the bottom edge (`playerBottom`).
pub const BOTTOM: f32 = 16.0;
/// Seconds of pointer samples the release speed is read from.
const TRAIL: f64 = 0.08;

/// The curve of every card tween, in one place: how far catalogue curve `id` has come (0 to 1) `t` seconds after its
/// start, or the Reduce Motion fade (`Reduced`) when `reduce`.
pub fn tween(id: Id, t: f64, reduce: bool) -> f64 {
    let id = if reduce { Id::Reduced } else { id };
    id.curve().progress(t.max(0.0))
}

/// What the view needs to draw the card at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CardLook {
    /// The card is drawn (appearing, there or leaving).
    pub shown: bool,
    /// 0...1.
    pub opacity: f32,
    /// Scale of the whole card.
    pub scale: f32,
    /// Offset to the right in points.
    pub dx: f32,
    /// The still: 0 (its place in the card) ... 1 (the whole picture).
    pub zoom: f32,
    /// The still turns into the picture: it covers the change to the next episode.
    pub turning: bool,
    /// Offset of the drag in points.
    pub drag: (f32, f32),
    /// 0...1: the glass card under the still, and the gradient.
    pub details: f32,
    /// 0...1: the still itself; it goes over the first picture of the next episode.
    pub image: f32,
}

/// The start times that make the card's look.
#[derive(Clone, Debug, Default)]
pub struct CardMotion {
    wanted: bool,
    since: f64,
    /// Appear level (0...1) at `since`.
    level0: f64,
    /// The still turns into the picture, and the title it left.
    turning: bool,
    from: String,
    zoom_since: f64,
    zoom0: f64,
    /// When the still began to go over the first new picture.
    image_out: Option<f64>,
    drag: (f32, f32),
    dragging: bool,
    released: f64,
    /// The share of the way back per second the pointer had when it let go.
    speed0: f64,
    /// The pointer's last samples: time and offset.
    trail: Vec<(f64, f32, f32)>,
    /// The glass card: the level at `details_since` and where it goes.
    details0: f64,
    details_on: bool,
    details_since: f64,
}

/// What the player says about the change the card covers.
#[derive(Clone, Copy, Debug)]
pub struct Turn<'a> {
    /// The title on screen.
    pub item: &'a str,
    /// The next one is still being planned.
    pub busy: bool,
    /// The first picture of the title on screen is up.
    pub picture: bool,
}

impl CardMotion {
    fn level(&self, now: f64, reduce: bool) -> f64 {
        let t = now - self.since;
        if self.wanted {
            let lag = if reduce { 0.0 } else { rule::APPEAR_LAG };
            self.level0 + (1.0 - self.level0) * tween(Id::CardAppear, t - lag, reduce)
        } else {
            self.level0 * (1.0 - tween(Id::CardDistance, t, reduce))
        }
    }

    /// Tells whether the VM wants the card up; starts the matching spring on a change.
    pub fn update(&mut self, wanted: bool, now: f64, reduce: bool) {
        if wanted == self.wanted {
            return;
        }
        self.level0 = self.level(now, reduce);
        self.set_details(wanted, now, reduce);
        self.wanted = wanted;
        self.since = now;
        if wanted {
            // A new card stands in its place; one that leaves stays where it was dragged to.
            self.drag = (0.0, 0.0);
            self.dragging = false;
        }
    }

    fn details(&self, now: f64, reduce: bool) -> f64 {
        let to = if self.details_on { 1.0 } else { 0.0 };
        self.details0 + (to - self.details0) * tween(Id::Toggle, now - self.details_since, reduce)
    }

    fn set_details(&mut self, on: bool, now: f64, reduce: bool) {
        self.details0 = self.details(now, reduce);
        self.details_on = on;
        self.details_since = now;
    }

    /// Zoom value 0...1 at `now`.
    fn zoom(&self, now: f64, reduce: bool) -> f64 {
        let t = now - self.zoom_since;
        if self.turning {
            self.zoom0 + (1.0 - self.zoom0) * tween(Id::CardZoom, t, reduce)
        } else {
            self.zoom0 * (1.0 - tween(Id::CardDistance, t, reduce))
        }
    }

    /// The card started the title after `from`: the still grows to the whole picture and covers the change.
    pub fn start_turn(&mut self, from: &str, now: f64, reduce: bool) {
        if self.turning || !self.wanted {
            return;
        }
        self.zoom0 = self.zoom(now, reduce);
        self.zoom_since = now;
        self.turning = true;
        self.image_out = None;
        self.from = from.to_owned();
        self.set_details(false, now, reduce);
    }

    /// The still covers the change to the next title.
    pub fn turning(&self) -> bool {
        self.turning
    }

    /// The new title may be loaded: no card is on its way, or it covers the old picture by now.
    pub fn covers(&self, now: f64) -> bool {
        !self.turning || now - self.zoom_since >= rule::SWAP
    }

    /// Follows the change while the still covers it: over the first new picture it fades away; after a failed one it goes
    /// back and leaves; without a picture it yields to the loading screen.
    pub fn follow(&mut self, p: Turn<'_>, now: f64, reduce: bool) {
        if !self.turning {
            return;
        }
        let since = now - self.zoom_since;
        if let Some(at) = self.image_out {
            if now - at >= rule::IMAGE_FADE {
                *self = CardMotion::default();
            }
        } else if !p.busy && p.item == self.from {
            self.zoom0 = self.zoom(now, reduce);
            self.zoom_since = now;
            self.turning = false;
            self.update(false, now, reduce);
        } else if !p.busy && p.picture && since >= rule::SWAP {
            self.image_out = Some(now);
        } else if rule::yields(since, None) {
            *self = CardMotion::default();
        }
    }

    /// The drag follows the pointer: freely to the right and down, stiffly to the left and up.
    pub fn drag_to(&mut self, dx: f32, dy: f32, now: f64) {
        let (x, y) = rule::dragged(f64::from(dx), f64::from(dy));
        self.dragging = true;
        self.drag = (x as f32, y as f32);
        self.trail.retain(|(t, _, _)| now - t <= TRAIL);
        self.trail.push((now, dx, dy));
    }

    /// The pointer lets go at the offset it was dragged by: `true` when the card is pushed away, else it springs back with
    /// the pointer's speed.
    pub fn release(&mut self, dx: f32, dy: f32, now: f64) -> bool {
        let (vx, vy) = match self.trail.first() {
            Some(&(t, x, y)) if now - t > 1e-3 && now - t <= 2.0 * TRAIL => {
                let dt = now - t;
                (f64::from(dx - x) / dt, f64::from(dy - y) / dt)
            }
            _ => (0.0, 0.0),
        };
        self.trail.clear();
        self.dragging = false;
        self.released = now;
        let (x, y) = (f64::from(self.drag.0), f64::from(self.drag.1));
        let way = x * x + y * y;
        self.speed0 = if way > 0.0 {
            -(vx * x + vy * y) / way
        } else {
            0.0
        };
        let ends = |at: f32, v: f64| {
            f64::from(at)
                + swiftly_motion::scroll::project(v, swiftly_motion::tuning::DECELERATION_NORMAL)
        };
        rule::swiped_away(f64::from(dx), f64::from(dy), ends(dx, vx), ends(dy, vy))
    }

    /// The share of the drag that is left at `now`.
    fn drag_left(&self, now: f64, reduce: bool) -> f32 {
        // A pushed card leaves from where it is.
        if self.dragging || !self.wanted {
            return 1.0;
        }
        let t = (now - self.released).max(0.0);
        if reduce {
            return (1.0 - tween(Id::Reduced, t, true)) as f32;
        }
        let w = rule::DISTANCE_OMEGA;
        ((1.0 + (w - self.speed0) * t) * (-w * t).exp()) as f32
    }

    /// Whether anything still moves (the screen keeps asking for frames).
    pub fn moving(&self, now: f64) -> bool {
        let settled = |id: Id, since: f64| now - since >= id.curve().settle_seconds();
        let level = if self.wanted {
            settled(Id::CardAppear, self.since + rule::APPEAR_LAG)
        } else {
            self.level0 <= 0.0 || settled(Id::CardDistance, self.since)
        };
        !level
            || self.turning
            || (self.details0 > 0.0 || self.details_on) && !settled(Id::Toggle, self.details_since)
            || self.zoom0 > 0.0 && !settled(Id::CardDistance, self.zoom_since)
            || !self.dragging
                && self.drag != (0.0, 0.0)
                && !settled(Id::CardDistance, self.released)
    }

    /// The look at `now`.
    pub fn look(&self, now: f64, reduce: bool) -> CardLook {
        let level = self.level(now, reduce).clamp(0.0, 1.0);
        let left = self.drag_left(now, reduce);
        let (scale, dx) = if reduce {
            (1.0, 0.0)
        } else {
            (
                rule::START_METRIC + (1.0 - rule::START_METRIC) * level,
                rule::OFFSET * (1.0 - level),
            )
        };
        let gone = self
            .image_out
            .map_or(0.0, |at| tween(Id::Reveal, now - at, reduce));
        CardLook {
            shown: self.wanted || level > 0.004,
            opacity: level as f32,
            scale: scale as f32,
            dx: dx as f32,
            zoom: self.zoom(now, reduce) as f32,
            turning: self.turning,
            drag: (self.drag.0 * left, self.drag.1 * left),
            details: self.details(now, reduce).clamp(0.0, 1.0) as f32,
            image: (1.0 - gone) as f32,
        }
    }
}

/// Fetches the picture of the next episode (raw image bytes); blocks, runs on a worker thread. `None` = placeholder stays.
pub type StillSource = Arc<dyn Fn() -> Option<Vec<u8>> + Send + Sync>;

enum Fetch {
    Idle,
    Loading,
    Failed,
    Ready(u32, u32, Vec<u8>),
}

/// The episode picture of the card, through the same path as the trickplay strip: fetched off-thread, decoded once, written
/// into one reserved region of the image page. It fades in like every picture (`Picture.fade`) once it has arrived; until
/// then its place is black.
pub struct CardStill {
    source: StillSource,
    /// The device size the picture is drawn at: it is cut to that aspect and scaled to exactly that size (never up).
    fit: Option<(u32, u32)>,
    /// The next-episode card's own place on the image page, not the shelf the cards of the season fill.
    own_place: bool,
    fetch: Arc<Mutex<Fetch>>,
    slot: Option<ImageSlot>,
    /// The picture in its slot; it is written again when the card got another cell.
    image: Option<ImageId>,
    arrived: Option<f64>,
    /// It was asked for on screen before it had come: then it fades in. One that is there already stands at once.
    waited: bool,
}

/// The arrival of a picture that was there before anybody looked: its fade is long over.
const LONG_AGO: f64 = -1.0e6;

/// The room for the pictures of the episode strip: a cell per card in view, passed on when a card leaves the view. With a
/// region per episode a season filled the page, and whoever came last stayed empty: the running episode (F-336), the
/// next-episode card (F-327).
#[derive(Default)]
pub struct StillCells {
    free: Vec<ImageSlot>,
}

impl StillCells {
    /// The pictures of `stills` in `window` and of the `running` episode, which gets its cell first and keeps it.
    pub fn poll(
        &mut self,
        stills: &mut [Option<CardStill>],
        window: &std::ops::Range<usize>,
        running: Option<usize>,
        cx: &Cx,
        now: f64,
        reduce: bool,
    ) -> Vec<Option<(ImageId, f32)>> {
        for (i, still) in stills.iter_mut().enumerate() {
            if !window.contains(&i)
                && running != Some(i)
                && let Some(still) = still
            {
                self.free.extend(still.slot.take());
                still.image = None;
            }
        }
        let mut images = vec![None; stills.len()];
        for i in running
            .into_iter()
            .chain(window.clone().filter(|i| running != Some(*i)))
        {
            let Some(Some(still)) = stills.get_mut(i) else {
                continue;
            };
            if still.slot.is_none() {
                // The running tile is larger than the others: no cell of theirs fits it.
                let free = if running == Some(i) {
                    None
                } else {
                    self.free.pop()
                };
                still.slot = free.or_else(|| still.room(cx));
            }
            images[i] = still.poll(cx, now, reduce);
        }
        images
    }

    /// The page's shelf is emptied: the cells are gone with it.
    pub fn clear(&mut self) {
        self.free.clear();
    }
}

impl CardStill {
    /// For a source; nothing is fetched before the first [`poll`](Self::poll).
    pub fn new(source: StillSource) -> CardStill {
        CardStill {
            source,
            fit: None,
            own_place: false,
            fetch: Arc::new(Mutex::new(Fetch::Idle)),
            slot: None,
            image: None,
            arrived: None,
            waited: false,
        }
    }

    /// The picture of the next-episode card: at most as large as it is asked for, in a place of its own (F-327: after a look
    /// at the episodes their shelf was full, and the card stayed black).
    pub fn for_card(source: StillSource) -> CardStill {
        let (w, h) = swiftly_ui::PREVIEW_MAX;
        let mut still = CardStill::new(source).fitted(w, h);
        still.own_place = true;
        still
    }

    /// Cut and scaled to `tw x th` device pixels once it has arrived (drawn 1:1 instead of stretched by the GPU).
    pub fn fitted(mut self, tw: u32, th: u32) -> CardStill {
        self.fit = Some((tw, th));
        self
    }

    /// A cell as large as the picture is asked for.
    fn room(&self, cx: &Cx) -> Option<ImageSlot> {
        let (w, h) = self.fit?;
        cx.images.borrow_mut().reserve_still(w, h)
    }

    /// Starts the fetch, once; the picture is then there when the card comes into view.
    pub fn fetch(&self) {
        let mut f = self.fetch.lock().unwrap_or_else(PoisonError::into_inner);
        if !matches!(*f, Fetch::Idle) {
            return;
        }
        *f = Fetch::Loading;
        let (state, source, fit) = (Arc::clone(&self.fetch), Arc::clone(&self.source), self.fit);
        std::thread::spawn(move || {
            let done = source()
                .and_then(|b| swiftly_images::decode::decode(&b, 0).ok())
                .map(|d| match fit {
                    Some((tw, th)) => crate::hub::fit_fill(&d, tw, th),
                    None => d,
                })
                .map_or(Fetch::Failed, |d| Fetch::Ready(d.width, d.height, d.rgba));
            *state.lock().unwrap_or_else(PoisonError::into_inner) = done;
        });
    }

    /// The shelf was emptied: the picture takes a new place on it and stands there at once, it is not fetched again.
    pub fn moved(mut self) -> CardStill {
        self.slot = None;
        self.image = None;
        self
    }

    /// The image and its opacity at `now` (seconds), once it has arrived.
    pub fn poll(&mut self, cx: &Cx, now: f64, reduce: bool) -> Option<(ImageId, f32)> {
        self.fetch();
        {
            let f = self.fetch.lock().unwrap_or_else(PoisonError::into_inner);
            if self.image.is_none()
                && let Fetch::Ready(w, h, px) = &*f
            {
                let mut images = cx.images.borrow_mut();
                if self.slot.is_none() {
                    self.slot = if self.own_place {
                        images.reserve_card_still(*w, *h)
                    } else {
                        images.reserve_still(*w, *h)
                    };
                }
                if self.slot.is_none() && std::env::var_os("SWIFTLY_DESKTOP_TRACE_IMAGES").is_some()
                {
                    eprintln!("swiftly-desktop: episode still {w}x{h}: the image page has no room");
                }
                self.image = self.slot.and_then(|s| images.fill(&s, *w, *h, px));
                if self.image.is_some() {
                    // Back in view it stands there at once; it fades in only the first time.
                    self.arrived
                        .get_or_insert(if self.waited { now } else { LONG_AGO });
                }
            }
            self.waited = true;
        }
        let at = self.arrived?;
        let k = tween(Id::Picture, now - at, reduce);
        self.image.map(|id| (id, k as f32))
    }

    /// Whether the picture is still fading in or on its way.
    pub fn moving(&self, now: f64) -> bool {
        match self.arrived {
            Some(at) => now - at < Id::Picture.curve().settle_seconds(),
            None => matches!(
                *self.fetch.lock().unwrap_or_else(PoisonError::into_inner),
                Fetch::Loading
            ),
        }
    }
}

/// The glass card in the window: [`WIDTH`] wide, less only where the window has no room for it between the page margins,
/// its right edge at the page margin `edge`, `bottom` over the lower edge. Once the still grows a drag no longer applies.
pub fn card_rect(win_w: f32, win_h: f32, edge: f32, bottom: f32, look: &CardLook) -> Rect {
    let w = WIDTH.min(win_w - 2.0 * edge).max(0.0);
    let drag = if look.zoom > 0.0 {
        (0.0, 0.0)
    } else {
        look.drag
    };
    Rect::new(
        win_w - edge - w + look.dx + drag.0,
        win_h - bottom - HEIGHT + drag.1,
        w,
        HEIGHT,
    )
}

/// The still: in the top left corner of `card`, and from there linearly to the whole window (`EpisodeCard.frameRect`).
pub fn thumb_rect(win_w: f32, win_h: f32, card: Rect, look: &CardLook) -> Rect {
    let (x, y, w, h) = rule::frame_rect(
        (
            f64::from(card.x + PAD),
            f64::from(card.y + PAD),
            f64::from(THUMB_W),
            f64::from(THUMB_H),
        ),
        (f64::from(win_w), f64::from(win_h)),
        f64::from(look.zoom),
    );
    Rect::new(x as f32, y as f32, w as f32, h as f32)
}

/// Whether a point lies in a rectangle.
pub fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

/// Scale of a skip glyph `t` seconds after a seek: a bounce that dips and returns, speed 1.7 (`PS:1826`).
pub fn bounce(t: f64) -> f32 {
    let d = 0.6 / 1.7;
    if !(0.0..d).contains(&t) {
        return 1.0;
    }
    1.0 - 0.15 * (std::f64::consts::PI * t / d).sin() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(item: &str, busy: bool, picture: bool) -> Turn<'_> {
        Turn {
            item,
            busy,
            picture,
        }
    }

    /// A card that stands and whose still has started to grow at second 3.
    fn started() -> CardMotion {
        let mut m = CardMotion::default();
        m.update(true, 0.0, false);
        m.start_turn("a", 3.0, false);
        m
    }

    #[test]
    fn appears_after_the_delay_and_leaves_from_where_it_is() {
        let mut m = CardMotion::default();
        m.update(true, 10.0, false);
        assert_eq!(m.look(10.1, false).opacity, 0.0);
        assert!(m.look(10.5, false).opacity > 0.3);
        let l = m.look(12.0, false);
        assert!(l.opacity > 0.999 && (l.scale - 1.0).abs() < 0.001 && l.dx < 0.1);
        m.update(false, 12.0, false);
        assert!(m.look(12.1, false).opacity < 1.0);
        assert!(!m.look(14.0, false).shown);
        assert!(!m.moving(14.0));
    }

    #[test]
    fn reduce_motion_fades_shortly_without_scale() {
        let mut m = CardMotion::default();
        m.update(true, 0.0, true);
        let l = m.look(0.07, true);
        // Half of the 0.14 s of `SwiftlyMotion.reducedFade`: the design's ease-out has done 96.6 % of the way.
        assert!((l.opacity - 0.966).abs() < 0.01 && l.scale == 1.0 && l.dx == 0.0);
    }

    /// F-336: in a season longer than the page has room for, every card in view shows its picture, the running one too,
    /// wherever the strip is scrolled to, and the next-episode card after it.
    #[test]
    fn every_card_in_view_has_its_picture_however_long_the_season_is() {
        let cx = crate::frame_surface::app_cx();
        // The rest of the page is taken, as after a few screens.
        let px = vec![9_u8; 256 * 256 * 4];
        while cx.add_image(256, 256, &px).is_some() {}
        let picture = swiftly_images::fixture::png("episode", 640, 360);
        let source = move || -> StillSource {
            let picture = picture.clone();
            Arc::new(move || Some(picture.clone()))
        };
        // Tiles of 260 points at scale 2, the running one larger.
        let running = 5;
        let mut stills: Vec<Option<CardStill>> = (0..60)
            .map(|i| {
                let (w, h) = if i == running { (603, 339) } else { (520, 293) };
                Some(CardStill::new(source()).fitted(w, h))
            })
            .collect();
        let mut cells = StillCells::default();
        for window in [4..14, 20..32, 48..60, 0..12] {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
            loop {
                let images = cells.poll(&mut stills, &window, Some(running), &cx, 1.0, false);
                let missing: Vec<usize> = window
                    .clone()
                    .chain([running])
                    .filter(|i| images[*i].is_none())
                    .collect();
                if missing.is_empty() {
                    let mut places: Vec<_> = images.iter().flatten().map(|i| i.0.uv).collect();
                    let count = places.len();
                    places.sort_by(|a, b| a.partial_cmp(b).expect("numbers"));
                    places.dedup();
                    assert_eq!(places.len(), count, "no two cards share a place");
                    break;
                }
                assert!(
                    std::time::Instant::now() < until,
                    "{window:?}: {missing:?} stay empty"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        assert!(
            cx.images
                .borrow_mut()
                .reserve_card_still(640, 360)
                .is_some()
        );
    }

    /// F-327: the strip of a season took all the room for stills; the next episode's picture is on the card all the same.
    #[test]
    fn the_card_shows_its_picture_after_a_season_filled_the_still_shelf() {
        let cx = crate::frame_surface::app_cx();
        while cx.images.borrow_mut().reserve_still(650, 366).is_some() {}
        assert!(cx.images.borrow_mut().reserve_still(640, 360).is_none());
        let picture = swiftly_images::fixture::png("next", 1280, 720);
        let mut still = CardStill::for_card(Arc::new(move || Some(picture.clone())));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let shown = loop {
            if let Some(shown) = still.poll(&cx, 1.0, false) {
                break shown;
            }
            assert!(
                std::time::Instant::now() < until,
                "the card's place stayed black"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(still.poll(&cx, 9.0, false), Some((shown.0, 1.0)));
    }

    #[test]
    fn the_card_stands_in_the_corner_and_the_still_grows_to_the_window() {
        let still = CardLook::default();
        let card = card_rect(1280.0, 800.0, 20.0, BOTTOM, &still);
        assert_eq!((card.w, card.h), (340.0, 130.0));
        assert_eq!((card.x + card.w, card.y + card.h), (1260.0, 784.0));
        let thumb = thumb_rect(1280.0, 800.0, card, &still);
        assert_eq!((thumb.x, thumb.y), (card.x + 12.0, card.y + 12.0));
        assert_eq!((thumb.w, thumb.h), (96.0, 54.0));
        // A narrow window caps the card at 60 % of the width.
        // Its whole width as long as it fits between the margins (`SwiftlyPlayerNextCard.width`).
        assert!((card_rect(500.0, 500.0, 20.0, BOTTOM, &still).w - 340.0).abs() < 0.01);
        assert!((card_rect(375.0, 500.0, 20.0, BOTTOM, &still).w - 335.0).abs() < 0.01);
        let whole = CardLook { zoom: 1.0, ..still };
        let r = thumb_rect(1280.0, 800.0, card, &whole);
        assert!(r.x.abs() < 0.01 && r.y.abs() < 0.01);
        assert!((r.w - 1280.0).abs() < 0.01 && (r.h - 800.0).abs() < 0.01);
    }

    #[test]
    fn the_still_covers_the_change_and_goes_over_the_first_picture() {
        let mut m = started();
        assert!(!m.covers(3.3) && m.covers(3.7));
        m.follow(turn("a", true, true), 3.7, false);
        let l = m.look(3.7, false);
        assert!(l.zoom > 0.98 && l.details < 0.01 && l.image == 1.0 && l.turning);
        // Loaded, no picture yet: it stays.
        m.follow(turn("b", false, false), 4.0, false);
        assert!(m.turning() && m.look(4.0, false).image == 1.0);
        m.follow(turn("b", false, true), 4.2, false);
        assert!(m.look(4.5, false).image < 0.05);
        m.follow(turn("b", false, true), 4.7, false);
        assert!(!m.turning() && !m.look(4.7, false).shown);
    }

    #[test]
    fn a_failed_change_takes_the_still_back_and_a_missing_picture_yields() {
        let mut m = started();
        m.follow(turn("a", false, true), 4.0, false);
        assert!(!m.turning());
        assert!((m.look(4.0, false).zoom - 1.0).abs() < 0.01);
        assert!(m.look(4.2, false).zoom < 0.5 && !m.look(6.0, false).shown);
        let mut m = started();
        m.follow(turn("b", false, false), 7.9, false);
        assert!(m.turning());
        m.follow(turn("b", false, false), 8.1, false);
        assert!(!m.turning() && !m.look(8.1, false).shown);
    }

    #[test]
    fn a_drag_is_stiff_to_the_left_and_a_fling_pushes_the_card_away() {
        let mut m = CardMotion::default();
        m.update(true, 0.0, false);
        m.drag_to(-50.0, 30.0, 2.0);
        assert_eq!(m.look(2.0, false).drag, (-10.0, 30.0));
        assert!(!m.release(-50.0, 30.0, 3.0), "held still: it springs back");
        assert!(m.look(4.5, false).drag.1.abs() < 0.01);
        // 40 points in 40 ms: the fling would carry it far beyond twice the distance.
        m.drag_to(10.0, 0.0, 5.0);
        m.drag_to(50.0, 0.0, 5.04);
        assert!(m.release(50.0, 0.0, 5.04));
        m.drag_to(71.0, 0.0, 7.0);
        assert!(m.release(71.0, 0.0, 9.0));
    }

    #[test]
    fn bounce_dips_and_returns() {
        assert!(bounce(0.1) < 1.0);
        assert_eq!(bounce(1.0), 1.0);
        assert_eq!(bounce(-1.0), 1.0);
    }
}
