//! The player comes and goes over the page (`Parts/PlayerRecede.swift`, `PlayerFrame.swift`): the player's fade leads, the
//! page's content steps back under it with the same spring and comes forward again when the player leaves. The page's
//! header row, the look's glow and the sidebar only give way to the fade.
//!
//! The film is the window's bottom layer, under everything the interface paints, so the page itself has to thin out for the
//! picture to show: both lists are kept and mixed, the page by what is left of the fade, the player by the fade.
use crate::page_recede::{self, Stand};
use std::ops::Range;
use swiftly_motion::Blend;
use swiftly_motion::catalogue::Id;
use swiftly_render::DrawList;

/// The content's scale and opacity with the player fully open (`SwiftlyPlayerRecede.openScale`, `openOpacity`).
const OPEN_SCALE: f64 = 0.94;
const OPEN_OPACITY: f64 = 0.55;

/// The content's scale for a progress of the player (0 closed, 1 open); it never scales with reduced motion.
fn scale(progress: f64, reduced: bool) -> f64 {
    if reduced {
        1.0
    } else {
        1.0 - (1.0 - OPEN_SCALE) * progress.clamp(0.0, 1.0)
    }
}

/// The content's opacity for a progress of the player.
fn opacity(progress: f64) -> f64 {
    1.0 - (1.0 - OPEN_OPACITY) * progress.clamp(0.0, 1.0)
}

/// The page as it was last drawn without a player.
struct Page {
    list: DrawList,
    /// The quads that step back (see [`content`]).
    content: Range<usize>,
    /// The start of the content column.
    left: f32,
}

/// The part of the page's quads `page` that steps back. A title page's picture and the colour behind it stand
/// (`SeriesPageFrame`: they are backgrounds behind the receding column), and so does the row with the way back, the title and
/// the share button (`DetailHeaderReader`, `fadingUnderSubpageHeader`): the page draws them first and last.
fn content(list: &DrawList, page: Range<usize>) -> Range<usize> {
    let quads = list.quads();
    let mut end = page.end.min(quads.len());
    let first = page.start.min(end);
    let start = quads[first..end]
        .iter()
        .rposition(|q| q.corner_fade)
        .map_or(first, |i| first + i + 1);
    let header = 2.0 * crate::desk::TOP_CENTER;
    while end > start && quads[end - 1].rect.max_y() <= header {
        end -= 1;
    }
    start..end
}

/// What one frame of the suite drew.
pub(crate) struct Drawn {
    /// The list is the player's.
    pub player: bool,
    /// The quads of the page without its snow, which stands (`PageFrames`: `snowFall` lies around the receding content);
    /// what follows lies over the page (the header row, strips, cards).
    pub page: Range<usize>,
    /// See [`Page::left`].
    pub left: f32,
    /// The change shows at once: another card already carries the picture over.
    pub at_once: bool,
}

/// The transition between the page and the player.
pub(crate) struct PlayerRecede {
    progress: Blend,
    /// How much of the player the last frame showed (0 the page, 1 the player).
    shown: f32,
    page: Option<Page>,
    player: Option<DrawList>,
}

impl PlayerRecede {
    pub fn new() -> PlayerRecede {
        PlayerRecede {
            progress: Blend::new(0.0),
            shown: 0.0,
            page: None,
            player: None,
        }
    }

    /// The window as it was last drawn without a player.
    pub fn last_page(&self) -> Option<&DrawList> {
        self.page.as_ref().map(|p| &p.list)
    }

    /// Whether the player still comes or goes.
    pub fn moving(&self) -> bool {
        self.progress.is_active()
    }

    /// How much of the player the last frame showed: the window's ground behind the film goes with it.
    pub fn shown(&self) -> f32 {
        self.shown
    }

    /// The player is on its way out: its last picture has to stay under the interface.
    pub fn leaving(&self) -> bool {
        self.moving() && self.progress.target() == 0.0
    }

    /// Takes what the suite drew at `now` (ms) and turns it into the picture of this moment.
    pub fn compose(&mut self, list: &mut DrawList, drawn: &Drawn, now: f64, reduced: bool) {
        if drawn.player {
            self.player = Some(list.clone());
        } else {
            self.page = Some(Page {
                content: content(list, drawn.page.clone()),
                list: list.clone(),
                left: drawn.left,
            });
        }
        let s = now / 1000.0;
        let target = f64::from(u8::from(drawn.player));
        if drawn.at_once || self.page.is_none() || self.player.is_none() {
            self.progress.jump(target);
        } else {
            let id = if reduced { Id::Reduced } else { Id::Sheet };
            self.progress.retarget(s, target, id.curve());
        }
        let moving = self.progress.settle(s);
        let p = self.progress.value(s).clamp(0.0, 1.0);
        self.shown = p as f32;
        if !moving {
            // At rest: only what a next change needs is kept.
            if !drawn.player {
                self.player = None;
            }
            return;
        }
        let (Some(page), Some(player)) = (&self.page, &self.player) else {
            return;
        };
        let mut out = page.list.clone();
        let stand = Stand {
            scale: scale(p, reduced) as f32,
            opacity: opacity(p) as f32,
            anchor: ((page.left + out.width()) / 2.0, out.height() / 2.0),
        };
        page_recede::place(&mut out, page.content.clone(), page.left, stand);
        out.fade((1.0 - p) as f32);
        let mut over = player.clone();
        over.fade(p as f32);
        // The player is drawn 1:1, the pages at the window's own scale: both in the points of the list just drawn.
        out.rebase_scale(list.scale());
        over.rebase_scale(list.scale());
        list.clear();
        list.append_shifted(&out, 0.0);
        list.append_shifted(&over, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_render::{Color, Rect};

    fn drawn(player: bool) -> Drawn {
        Drawn {
            player,
            page: 0..1,
            left: 0.0,
            at_once: false,
        }
    }

    fn page() -> DrawList {
        let mut l = DrawList::new(1000.0, 600.0, 1.0);
        l.fill(Rect::new(300.0, 100.0, 100.0, 100.0), Color::WHITE, 0.0);
        l
    }

    fn player() -> DrawList {
        let mut l = DrawList::new(500.0, 300.0, 2.0);
        l.fill(Rect::new(0.0, 0.0, 500.0, 300.0), Color::BLACK, 0.0);
        l
    }

    #[test]
    fn the_mapping_is_the_shared_one() {
        assert_eq!((scale(0.0, false), opacity(0.0)), (1.0, 1.0));
        assert!((scale(1.0, false) - 0.94).abs() < 1e-9);
        assert!((opacity(1.0) - 0.55).abs() < 1e-9);
        assert_eq!(scale(1.0, true), 1.0);
        assert!((scale(9.0, false) - 0.94).abs() < 1e-9);
    }

    #[test]
    fn the_page_steps_back_under_the_player_and_comes_again() {
        let mut r = PlayerRecede::new();
        let mut l = page();
        r.compose(&mut l, &drawn(false), 0.0, false);
        assert!(!r.moving());
        assert_eq!(l.quads().len(), 1);
        let mut l = player();
        r.compose(&mut l, &drawn(true), 100.0, false);
        assert!(r.moving() && !r.leaving());
        assert_eq!((l.quads().len(), l.quads()[1].opacity), (2, 0.0));
        let mut l = player();
        r.compose(&mut l, &drawn(true), 200.0, false);
        let (under, over) = (l.quads()[0], l.quads()[1]);
        assert!(over.opacity > 0.0 && over.opacity < 1.0);
        assert!(under.opacity < 1.0 - over.opacity);
        // In the player's points the page's tile is half as wide, and a little less for the step back.
        assert!(under.rect.w < 50.0 && under.rect.w > 47.0);
        // Closed in the middle: it turns round where it is.
        let mut l = page();
        r.compose(&mut l, &drawn(false), 200.0, false);
        assert!(r.leaving());
        assert!((l.quads()[1].opacity - over.opacity).abs() < 0.001);
        assert_eq!(r.shown(), l.quads()[1].opacity);
        let mut l = page();
        r.compose(&mut l, &drawn(false), 3000.0, false);
        assert!(!r.moving());
        assert_eq!(r.shown(), 0.0);
        assert_eq!(l.quads(), page().quads());
    }

    /// F-357: the film ends, the page comes back under it. In that first moment nothing of the page may show, its glass
    /// neither: seen in the picture, over a film as bright as the test's ground.
    #[test]
    fn the_glass_of_the_page_goes_and_comes_with_it() {
        let glass = Rect::new(400.0, 200.0, 200.0, 50.0);
        let page = || {
            let mut l = page();
            let tone = swiftly_render::GlassTone {
                multiply: 0.6,
                bright_scale: 0.1,
                bright_knee: 0.45,
                cap: [0.3; 3],
                lift: 0.02,
            };
            let tint = Color::new(0.1, 0.1, 0.1, 0.4);
            l.backdrop_glass(glass, 20.0, 1.0, tint, &tone, 12.0);
            l
        };
        let film = Color::new(0.8, 0.8, 0.8, 1.0);
        let level = |l: &DrawList| {
            let sources = swiftly_render::Sources::default();
            let i = swiftly_render::SoftwareRenderer::render(l, film, &sources);
            let at = |v: f32| (v * l.scale()) as usize;
            // The middle of the glass, in this list's own points.
            let k = l.width() / 1000.0;
            i.pixels[(at(225.0 * k) * i.width + at(500.0 * k)) * 4]
        };
        // A player that paints one small control, nothing over the glass.
        let player = || {
            let mut l = DrawList::new(1000.0, 600.0, 1.0);
            l.fill(Rect::new(0.0, 0.0, 10.0, 10.0), Color::WHITE, 0.0);
            l
        };
        let bare = level(&player());
        let whole = level(&page());
        assert!(whole + 60 < bare, "the glass is dark: {whole} on {bare}");

        let mut r = PlayerRecede::new();
        r.compose(&mut page(), &drawn(false), 0.0, false);
        let mut l = player();
        r.compose(&mut l, &drawn(true), 10.0, false);
        assert_eq!(level(&l), whole, "opening begins with the page as it is");
        r.compose(&mut player(), &drawn(true), 3000.0, false);
        assert!(!r.moving());
        let mut l = page();
        r.compose(&mut l, &drawn(false), 3010.0, false);
        assert_eq!(level(&l), bare, "the first moment shows the film alone");
        // It comes back without a jump at the end.
        let mut last = bare;
        for at in (1..=40)
            .map(|i| 3010.0 + f64::from(i) * 16.0)
            .chain([9000.0])
        {
            let mut l = page();
            r.compose(&mut l, &drawn(false), at, false);
            let next = level(&l);
            assert!(next.abs_diff(last) < 40, "at {at}: {last} to {next}");
            last = next;
        }
        assert!(!r.moving());
        assert_eq!(last, whole);
    }

    /// F-241: a button of the player comes and goes with the player, by its one opacity. Over a bright film it never stands out
    /// more than at rest, and nothing of it is left at the end.
    #[test]
    fn the_glass_of_the_player_goes_and_comes_with_it() {
        let button = Rect::new(700.0, 100.0, 40.0, 40.0);
        let player = || {
            let mut l = DrawList::new(1000.0, 600.0, 1.0);
            let full = Rect::new(0.0, 0.0, 1000.0, 600.0);
            l.fill(full, Color::new(0.0, 0.0, 0.0, 0.45), 0.0);
            // The glass over a film: one tint and no tone layers (`components::video_glass`).
            let tone = swiftly_render::GlassTone {
                multiply: 1.0,
                bright_scale: 0.0,
                bright_knee: 0.5,
                cap: [1.0; 3],
                lift: 0.0,
            };
            let tint = Color::new(0.161, 0.161, 0.169, 0.675);
            l.backdrop_glass(button, 16.0, 1.0, tint, &tone, 20.0);
            l.stroke(button, Color::new(1.0, 1.0, 1.0, 0.14), 1.0, 20.0);
            l
        };
        let page = || {
            let mut l = DrawList::new(1000.0, 600.0, 1.0);
            let full = Rect::new(0.0, 0.0, 1000.0, 600.0);
            l.fill(full, Color::new(0.06, 0.06, 0.06, 1.0), 0.0);
            l
        };
        // Glass and rim against the ground beside the button.
        let edge = |l: &DrawList| {
            let sources = swiftly_render::Sources::default();
            let film = Color::new(0.95, 0.95, 0.95, 1.0);
            let i = swiftly_render::SoftwareRenderer::render(l, film, &sources);
            let k = l.width() / 1000.0;
            let at = |x: f32, y: f32| {
                let to = |v: f32| (v * k * l.scale()) as usize;
                i32::from(i.pixels[(to(y) * i.width + to(x)) * 4])
            };
            let ground = at(720.0, 90.0);
            [at(720.0, 110.0) - ground, at(720.0, 100.0) - ground]
        };
        let rest = edge(&player());
        assert!(rest[0] < -40, "dark at rest: {rest:?}");
        let mut r = PlayerRecede::new();
        r.compose(&mut page(), &drawn(false), 0.0, false);
        let mut last = [0, 0];
        let mut run = |r: &mut PlayerRecede, up: bool, from: f64, frames: i32| {
            for n in 0..frames {
                let mut l = if up { player() } else { page() };
                r.compose(&mut l, &drawn(up), from + f64::from(n) * 16.0, false);
                let now = edge(&l);
                for (now, last) in now.iter().zip(&last) {
                    assert!(now.abs() <= rest[0].abs() + 2, "{now} over {rest:?}");
                    assert!((now - last).abs() < 25, "a jump: {last}, {now}");
                }
                if r.moving() && r.shown() < 0.1 {
                    // No more than its share of the tint, over the brightest ground there is.
                    let most = (0.675 * 255.0 * r.shown()) as i32 + 2;
                    assert!(now.iter().all(|v| v.abs() <= most), "{now:?}, {most}");
                }
                last = now;
            }
            last
        };
        // Opened, closed and opened again in the middle, then closed to the end.
        assert_eq!(run(&mut r, true, 10.0, 200), rest);
        run(&mut r, false, 4000.0, 8);
        run(&mut r, true, 4128.0, 200);
        assert_eq!(run(&mut r, false, 8000.0, 200), [0, 0]);
        assert!(!r.moving());
    }

    #[test]
    fn a_title_pages_picture_and_header_stand() {
        let mut l = DrawList::new(1000.0, 600.0, 1.0);
        // The colour behind the picture, the picture, the title, a tile, the way back.
        l.fill(Rect::new(0.0, 0.0, 100.0, 4.0), Color::BLACK, 0.0);
        let picture = Rect::new(380.0, 0.0, 620.0, 349.0);
        l.fill(picture, Color::WHITE, 0.0);
        l.fade_top_right(1, picture);
        l.fill(Rect::new(28.0, 180.0, 200.0, 30.0), Color::WHITE, 0.0);
        l.fill(Rect::new(28.0, 400.0, 100.0, 150.0), Color::WHITE, 0.0);
        l.fill(Rect::new(28.0, 34.0, 40.0, 40.0), Color::WHITE, 20.0);
        // Something the suite drew over the page.
        l.fill(Rect::new(300.0, 500.0, 40.0, 40.0), Color::WHITE, 0.0);
        assert_eq!(content(&l, 0..5), 2..4);
        // Snow before and after the page is no content.
        assert_eq!(content(&l, 3..4), 3..4);
        // Without a picture everything up to the header is content; an empty page has none.
        assert_eq!(content(&page(), 0..9), 0..1);
        assert_eq!(content(&DrawList::new(10.0, 10.0, 1.0), 0..0), 0..0);
    }

    #[test]
    fn a_first_frame_with_a_player_does_not_move() {
        let mut r = PlayerRecede::new();
        let mut l = player();
        r.compose(&mut l, &drawn(true), 0.0, false);
        assert!(!r.moving());
        assert_eq!(r.shown(), 1.0);
        assert_eq!(l.quads(), player().quads());
    }
}
