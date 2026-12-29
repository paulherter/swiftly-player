//! Winter on the desktop pages (Sources/Shared/SnowFall.swift, Rust-Pool/abn9-schnee-belege/REZEPT.md). Insert the
//! field between the page ground and the content so pictures, text, menus and the profile cover always win.
//!
//! One field for the window. Nothing is stepped: every flake's place is a formula of the snow's own clock
//! (`swiftly_design::snow_field`), which only runs while the snow is shown. A pause holds the clock, a new width
//! stretches the field, and nothing ever starts anew. With reduced motion it shows one still picture.
use std::f32::consts::{FRAC_PI_3, FRAC_PI_4};
use std::ops::Range;
use swiftly_design::snow_field::{self, SnowFlake};
use swiftly_design::snow_generated::SNOW_REACH;
use swiftly_render::{Color, DrawList, Rect, ShadowStyle};

/// The wake interval: a frame per display refresh.
const STEP: f64 = 1000. / 60.;
/// The moment of the snow's clock the still picture (reduced motion) shows.
const STILL: f64 = 4.0;

/// The snow of one window.
#[derive(Default)]
pub struct Snow {
    /// Seconds the snow has fallen while shown.
    clock: f64,
    /// The app time (ms) of the last frame while running; `None` after a pause, so the paused time never counts.
    last: Option<f64>,
    background: bool,
    still: bool,
}

fn draw(list: &mut DrawList, f: &SnowFlake, x: f32, y: f32, turn: f32) {
    let white = Color::new(1., 1., 1., f.opacity * snow_field::fade(y));
    if !f.crystal {
        let d = f.size;
        list.shadow(
            Rect::new(x - d / 2., y - d / 2., d, d),
            ShadowStyle {
                color: white,
                dx: 0.,
                dy: 0.,
                spread: 0.,
                blur: f.blur,
            },
            d / 2.,
        );
        return;
    }
    // Sample the round stroke with overlapping discs. No offscreen surface or atlas upload.
    let k = f.size / 11.;
    let mut dot = |dx: f32, dy: f32| {
        let d = 1.1 * k;
        list.fill(
            Rect::new(x + dx * k - d / 2., y + dy * k - d / 2., d, d),
            white,
            d / 2.,
        );
    };
    dot(0., 0.);
    for arm in 0..6 {
        let a = turn + arm as f32 * FRAC_PI_3;
        let (s, c) = a.sin_cos();
        for j in 1..=6 {
            let r = 5.5 * j as f32 / 6.;
            dot(c * r, s * r);
        }
        for b in [a - FRAC_PI_4, a + FRAC_PI_4] {
            let (v, u) = b.sin_cos();
            for r in [0.825, 1.65] {
                dot(3.025 * c + r * u, 3.025 * s + r * v);
            }
        }
    }
}

impl Snow {
    /// Holds the clock: the next frame goes on from the same place.
    pub fn pause(&mut self) {
        self.last = None;
    }
    /// The window came to the front or left it: behind others the snow stands.
    pub fn focus(&mut self, focused: bool) {
        self.background = !focused;
        self.pause();
    }
    /// Input happened. The snow no longer stops when nobody moves the pointer (it froze after a minute), so this only
    /// keeps the call sites.
    pub(crate) fn moved(&mut self, _now: f64) {}
    /// Reduced motion: one still snow picture instead of none.
    pub fn set_still(&mut self, still: bool) {
        if still != self.still {
            self.still = still;
            self.pause();
        }
    }
    /// When the next picture is due; `None` while the snow stands or is not shown.
    pub fn wake(&self, now: f64) -> Option<f64> {
        self.last
            .filter(|_| !self.background && !self.still)
            .map(|_| now + STEP)
    }

    /// Draws the two layers into `list`, a page and its ground. Returns the quads of the page between them.
    pub fn paint(&mut self, list: &mut DrawList, left: f32, now: f64) -> Range<usize> {
        self.paint_under(list, left, usize::MAX, now)
    }

    /// [`Snow::paint`] for a list that goes on over the page: the first `page` quads are the page and its ground, and the
    /// ones after them (a player, a menu) lie over both layers.
    pub fn paint_under(
        &mut self,
        list: &mut DrawList,
        left: f32,
        page: usize,
        now: f64,
    ) -> Range<usize> {
        let width = list.width() - left;
        let floor = list.height().min(SNOW_REACH);
        if width <= 0. || floor <= 0. {
            self.pause();
            return 0..page.min(list.quads().len());
        }
        if !self.background && !self.still {
            if let Some(last) = self.last {
                self.clock += (now - last).max(0.) / 1000.;
            }
            self.last = Some(now);
        }
        let t = if self.still { STILL } else { self.clock };
        let flakes: Vec<(SnowFlake, f32, f32, f32)> = snow_field::flakes(width)
            .map(|i| {
                let (x, y) = snow_field::position(i, t, width);
                (snow_field::flake(i), left + x, y, snow_field::turn(i, t))
            })
            .filter(|(_, _, y, _)| *y < floor)
            .collect();
        let before = list.quads().len();
        let page = page.clamp(before.min(1), before);
        list.push_clip(Rect::new(left, 0., width, floor));
        for (f, x, y, turn) in flakes.iter().filter(|f| !f.0.crystal) {
            draw(list, f, *x, *y, *turn);
        }
        list.pop_clip();
        let added = list.quads().len() - before;
        // The page's root background is the first quad. The flakes behind go under all children; the crystals in front
        // (below) stay at the end, over the content.
        list.quads_mut()[before.min(1)..].rotate_right(added);
        let content = before.min(1) + added..page + added;
        let behind = list.quads().len();
        list.push_clip(Rect::new(left, 0., width, floor));
        for (f, x, y, turn) in flakes.iter().filter(|f| f.0.crystal) {
            draw(list, f, *x, *y, *turn);
        }
        list.pop_clip();
        let added = list.quads().len() - behind;
        list.quads_mut()[content.end..].rotate_right(added);
        content
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_render::QuadKind;

    #[test]
    fn filled_at_once_bounded_between_ground_and_content() {
        let mut snow = Snow::default();
        let mut list = DrawList::new(1200., 900., 1.5);
        let frame = Rect::new(0., 0., 1200., 900.);
        list.fill(frame, Color::WHITE, 0.);
        list.image(frame, [0., 0., 1., 1.], Color::WHITE, 0.);
        let between = snow.paint(&mut list, 220., 0.);
        let q = list.quads();
        assert_eq!(q[0].rect.w, 1200.);
        // Ground, the dots behind, the content, then the crystals in front.
        let content = q.iter().position(|q| q.kind == QuadKind::Image).unwrap();
        assert!(content > 20, "{content}");
        assert_eq!(between, content..content + 1);
        assert!(q[1..content].iter().all(|q| q.kind == QuadKind::Shadow));
        assert!(q[content + 1..].iter().all(|q| q.kind != QuadKind::Shadow));
        let crystals = snow_field::flakes(980.)
            .filter(|&i| snow_field::flake(i).crystal && snow_field::position(i, 0., 980.).1 < 600.)
            .count();
        assert_eq!(
            q.len() > content + 1,
            crystals > 0,
            "crystals, and only they, in front"
        );
        assert!(
            q[1..]
                .iter()
                .filter(|q| q.kind != QuadKind::Image)
                .all(|q| q.clip == [220., 0., 1200., 600.])
        );
    }

    #[test]
    fn what_lies_over_the_page_lies_over_both_layers() {
        let mut snow = Snow::default();
        let mut list = DrawList::new(1200., 900., 1.);
        let frame = Rect::new(0., 0., 1200., 900.);
        list.fill(frame, Color::WHITE, 0.);
        list.image(frame, [0., 0., 1., 1.], Color::WHITE, 0.);
        list.fill(Rect::new(300., 800., 600., 80.), Color::WHITE, 40.);
        let content = snow.paint_under(&mut list, 220., 2, 4_000.);
        let q = list.quads();
        assert_eq!(content.len(), 1);
        assert_eq!(q[content.start].kind, QuadKind::Image);
        assert!(q.len() > content.end + 1, "crystals over the page");
        assert_eq!(q[q.len() - 1].rect.w, 600., "the player over all of it");
    }

    fn frame(snow: &mut Snow, width: f32, left: f32, now: f64) -> Vec<[f32; 2]> {
        let mut list = DrawList::new(width, 720., 1.);
        snow.paint(&mut list, left, now);
        list.quads().iter().map(|q| [q.rect.x, q.rect.y]).collect()
    }

    #[test]
    fn every_frame_moves_a_pause_holds_and_nothing_starts_anew() {
        let mut snow = Snow::default();
        let a = frame(&mut snow, 900., 100., 0.);
        assert_eq!(snow.wake(0.), Some(STEP));
        let b = frame(&mut snow, 900., 100., 8.);
        assert_ne!(a, b, "a frame 8 ms later moves the snow");
        assert_eq!(
            b,
            frame(&mut snow, 900., 100., 8.),
            "the same instant twice moves nothing"
        );
        // Paused for ten seconds (player, profile): the next frame stands where the last one was.
        snow.pause();
        assert_eq!(snow.wake(8.), None);
        assert_eq!(frame(&mut snow, 900., 100., 10_008.), b);
        assert!(snow.wake(10_008.).is_some());
        // Background: held, no wakes.
        snow.focus(false);
        assert_eq!(frame(&mut snow, 900., 100., 20_000.), b);
        assert_eq!(snow.wake(20_000.), None);
        snow.focus(true);
        frame(&mut snow, 900., 100., 20_100.);
        assert!(
            snow.wake(20_100.).is_some(),
            "it runs on without input, it never freezes after a minute"
        );
    }

    #[test]
    fn a_new_width_keeps_every_flake_at_its_height() {
        let mut snow = Snow::default();
        frame(&mut snow, 1200., 220., 0.);
        let t = snow.clock;
        let heights = |w: f32| {
            (0..20)
                .map(|i| snow_field::position(i, t, w).1)
                .collect::<Vec<_>>()
        };
        // The sidebar folds away at the same instant: the field is stretched, not spread anew.
        frame(&mut snow, 1200., 0., 0.);
        assert_eq!(snow.clock, t);
        assert_eq!(heights(980.), heights(1200.));
    }

    #[test]
    fn reduced_motion_shows_one_still_picture() {
        let mut snow = Snow::default();
        snow.set_still(true);
        let a = frame(&mut snow, 900., 0., 0.);
        assert!(!a.is_empty());
        assert_eq!(frame(&mut snow, 900., 0., 5_000.), a);
        assert_eq!(snow.wake(5_000.), None);
    }
}
