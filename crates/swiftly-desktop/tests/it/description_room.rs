//! The description block reserves the height it draws: the next section starts below it (and below its "Mehr"),
//! collapsed and open, in a narrow and a wide window, on the movie page and on the series page.

use swiftly_desktop::detail_screen::DetailScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_desktop::series_screen::SeriesScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn env(w: f32) -> Env {
    Env::new(Size::new(w, 900.0), 1.0, Idiom::Desktop)
}

fn bottom(f: [f32; 4]) -> f32 {
    f[1] + f[3]
}

#[test]
fn the_movie_page_puts_the_cast_below_the_description_collapsed_and_open() {
    for w in [900.0_f32, 1280.0, 1920.0] {
        let mut s = DetailScreen::new(env(w), Cx::deterministic(), Scenario::Ready);
        s.open(0.0);
        let mut now = 0.0;
        let settle = |s: &mut DetailScreen, now: &mut f64| {
            for _ in 0..120 {
                *now += 16.0;
                let _ = s.frame(*now);
            }
        };
        settle(&mut s, &mut now);
        for open in [false, true] {
            if open {
                let at = s.frame_of("overview").unwrap();
                s.touch_down(at[0] + 40.0, at[1] + 10.0, now);
                s.touch_up(at[0] + 40.0, at[1] + 10.0, now + 30.0);
                now += 30.0;
                settle(&mut s, &mut now);
            }
            let o = s.frame_of("overview").expect("the description");
            let c = s.frame_of("rail-row:cast").expect("the cast row");
            assert!(
                c[1] >= bottom(o),
                "w={w} open={open}: the cast starts at {} but the description ends at {}",
                c[1],
                bottom(o)
            );
        }
    }
}

#[test]
fn the_series_page_puts_the_tabs_below_the_description_collapsed_and_open() {
    for w in [900.0_f32, 1280.0, 1920.0] {
        let mut s = SeriesScreen::new(env(w), Cx::deterministic(), Scenario::Ready);
        s.open(0.0);
        let mut now = 0.0;
        let settle = |s: &mut SeriesScreen, now: &mut f64| {
            for _ in 0..120 {
                *now += 16.0;
                let _ = s.frame(*now);
            }
        };
        settle(&mut s, &mut now);
        for open in [false, true] {
            if open {
                let at = s.frame_of("overview").unwrap();
                s.touch_down(at[0] + 40.0, at[1] + 10.0, now);
                s.touch_up(at[0] + 40.0, at[1] + 10.0, now + 30.0);
                now += 30.0;
                settle(&mut s, &mut now);
            }
            let o = s.frame_of("overview").expect("the description");
            let t = s.frame_of("tab:0").expect("the first tab");
            assert!(
                t[1] >= bottom(o),
                "w={w} open={open}: the tabs start at {} but the description ends at {}",
                t[1],
                bottom(o)
            );
        }
    }
}
