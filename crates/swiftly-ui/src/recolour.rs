//! The change of the app-wide colours in one run (`Motion.recolor`: `withAnimation` around the change of a look). Whoever
//! owns the colours keeps the old and the new one and mixes them by [`recolour_share`]; while the run lasts every
//! [`Ui`](crate::Ui) builds its view again for each frame.

use crate::anim::{Animated, Motion};
use crate::ui::bump_theme;
use std::cell::Cell;

#[derive(Clone, Copy)]
struct Run {
    /// The motion until the first frame starts it.
    motion: Option<Motion>,
    share: Animated,
    /// The time of the last step, in the milliseconds of the frames.
    at: f64,
}

/// A step this far back comes from another clock: the run ends instead of waiting for it.
const OTHER_CLOCK_MS: f64 = 1000.0;

thread_local! {
    static RUN: Cell<Option<Run>> = const { Cell::new(None) };
}

/// The app-wide colours change with `motion` (a short fade under Reduce Motion), from the next frame on.
pub fn recolour(motion: Motion) {
    RUN.with(|r| {
        r.set(Some(Run {
            motion: Some(motion),
            share: Animated::new(0.0),
            at: f64::NEG_INFINITY,
        }));
    });
    bump_theme();
}

/// How much of the new colours shows: 0 the old ones, 1 the new ones (also when nothing changes).
pub fn recolour_share() -> f32 {
    RUN.with(Cell::get).map_or(1.0, |r| r.share.value() as f32)
}

/// Whether the colours are on their way.
pub fn recolours() -> bool {
    RUN.with(Cell::get).is_some()
}

/// One frame of any [`Ui`](crate::Ui) at `now`.
pub(crate) fn follow(now: f64, reduce: bool) {
    let Some(mut run) = RUN.with(Cell::get) else {
        return;
    };
    match run.motion.take() {
        Some(motion) => run.share.set_target(1.0, now, motion.resolved(reduce)),
        // The other surfaces of the same frame.
        None if now <= run.at && now > run.at - OTHER_CLOCK_MS => return,
        None if now < run.at => run.share = Animated::new(1.0),
        None => run.share.advance(now),
    }
    run.at = now;
    RUN.with(|r| r.set(run.share.is_active().then_some(run)));
    bump_theme();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cx, Env, Idiom, Node, Ui, feel};
    use swiftly_layout::{Alignment, Size};
    use swiftly_render::Color;

    /// A page in the app's colour: its red is the share of the new one.
    fn page(reduce: bool) -> Ui<()> {
        let mut env = Env::new(Size::new(10.0, 10.0), 1.0, Idiom::Desktop);
        env.reduce_motion = reduce;
        Ui::new(
            |_: &(), _: &Env, _: &Cx| {
                let c = Color::new(recolour_share(), 0.0, 0.0, 1.0);
                Node::rect(c, 0.0).frame(Some(10.0), Some(10.0), Alignment::CENTER)
            },
            (),
            env,
            Cx::deterministic(),
        )
    }

    fn red(u: &mut Ui<()>, now: f64) -> f32 {
        let list = u.frame(now);
        let q = list.quads().first().expect("the page");
        q.color.r
    }

    #[test]
    fn every_page_runs_to_the_new_colour_and_rests_there() {
        for reduce in [false, true] {
            let (mut a, mut b) = (page(reduce), page(reduce));
            assert!((red(&mut a, 0.0) - 1.0).abs() < 1e-6, "nothing changes");
            recolour(feel::change());
            assert!(a.needs_frame() && b.needs_frame());
            assert!(red(&mut a, 100.0) < 0.01, "it starts at the old colour");
            let half = red(&mut a, 160.0);
            assert!(half > 0.05 && half < 0.999, "on its way: {half}");
            assert!(
                (red(&mut b, 160.0) - half).abs() < 1e-6,
                "both show the same"
            );
            let mut now = 160.0;
            while recolours() {
                now += 16.0;
                assert!(now < 3000.0, "the run ends");
                let _ = a.frame(now);
            }
            assert!((red(&mut a, now) - 1.0).abs() < 1e-6);
            assert!((red(&mut b, now) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_page_on_another_clock_ends_the_run() {
        let mut u = page(false);
        recolour(feel::change());
        let _ = u.frame(50_000.0);
        assert!(recolours());
        let _ = u.frame(10.0);
        assert!(!recolours());
    }
}
