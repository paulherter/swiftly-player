//! Film and series page whose server is silent ask again by themselves, as Start and the library pages do (F-433).
//! That a page nobody looks at asks nothing, and the return of the server, are checked at `TitleWait` in `library_screen`.

use swiftly_desktop::detail_screen::DetailScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_desktop::series_screen::SeriesScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn env() -> Env {
    Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop)
}

/// Every button a page may offer for something that did not load.
const NOTICES: [&str; 4] = ["retry", "retry-similar", "retry-seasons", "retry-episodes"];

macro_rules! recovery {
    ($silent:ident, $ready:ident, $ty:ident) => {
        #[test]
        fn $silent() {
            let mut s = $ty::new(env(), Cx::deterministic(), Scenario::Offline);
            // Until it is opened the list lies in front and the page draws nothing.
            s.open(0.0);
            let mut now = 0.0;
            let _ = s.frame(now);
            let mut standing: Vec<&str> = Vec::new();
            // The pauses are 3, 6 and 12 s: (frames until, tries by then).
            for (to, tries) in [
                (2_800.0, 0),
                (3_500.0, 1),
                (8_500.0, 1),
                (9_800.0, 2),
                (22_000.0, 3),
            ] {
                while now < to {
                    now += 100.0;
                    let _ = s.frame(now);
                    // What the page offers once it has settled stands through every try: no blinking.
                    if now == 2_000.0 {
                        standing = NOTICES
                            .into_iter()
                            .filter(|n| s.frame_of(n).is_some())
                            .collect();
                        assert!(!standing.is_empty(), "the page says what is missing");
                    }
                    for n in &standing {
                        assert!(s.frame_of(n).is_some(), "{n} blinked at {now} ms");
                    }
                }
                assert_eq!(s.auto_retries(), tries, "at {to} ms");
            }
        }

        #[test]
        fn $ready() {
            let mut s = $ty::new(env(), Cx::deterministic(), Scenario::Ready);
            s.open(0.0);
            for t in 0..40 {
                let _ = s.frame(f64::from(t) * 1000.0);
            }
            assert_eq!(s.auto_retries(), 0);
        }
    };
}

recovery!(
    a_silent_film_page_asks_again_with_growing_pauses,
    a_loaded_film_page_never_asks_by_itself,
    DetailScreen
);
recovery!(
    a_silent_series_page_asks_again_with_growing_pauses,
    a_loaded_series_page_never_asks_by_itself,
    SeriesScreen
);
