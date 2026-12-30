//! Catalyst title transitions at fixed times. The desktop sidebar and the window's top row with the way back stay in place.
#![allow(clippy::unwrap_used)]

use swiftly_desktop::a11y_bridge;
use swiftly_desktop::suite::Suite;
use swiftly_layout::Size;
use swiftly_motion::catalogue::Id;
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;

fn tap_label(s: &mut Suite, now: &mut f64, label: &str) -> bool {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let id = built
        .update
        .nodes
        .iter()
        .find(|(_, x)| x.label() == Some(label))
        .map(|(i, _)| i.0);
    let Some(&(x, y)) = id.and_then(|i| built.centres.get(&i)) else {
        return false;
    };
    s.touch_down(x, y, *now);
    s.touch_up(x, y, *now + 40.0);
    *now += 80.0;
    true
}

/// Taps the first poster found; returns the time the push began.
fn open_a_title(s: &mut Suite, now: &mut f64) -> f64 {
    let before = s.pushes();
    for yi in 0..14 {
        for xi in 0..14 {
            let (x, y) = (
                1280.0 * (0.30 + 0.05 * xi as f32),
                800.0 * (0.25 + 0.05 * yi as f32),
            );
            s.touch_down(x, y, *now);
            let at = *now + 40.0;
            s.touch_up(x, y, at);
            *now += 80.0;
            if s.pushes() > before {
                return at;
            }
        }
    }
    panic!("no poster found");
}

#[test]
fn catalyst_titles_keep_the_header_still_during_entry_and_exit() {
    use swiftly_desktop::detail_screen::DetailScreen;
    use swiftly_desktop::home_data::Scenario;
    use swiftly_desktop::series_screen::SeriesScreen;
    for reduce in [false, true] {
        let mut env = Env::new(Size::new(1060.0, 800.0), 1.0, Idiom::Desktop);
        env.reduce_motion = reduce;
        let mut movie = DetailScreen::overlay(env, Cx::deterministic(), Scenario::Ready);
        let mut series = SeriesScreen::overlay(env, Cx::deterministic(), Scenario::Ready);
        movie.open(0.0);
        series.open(0.0);
        // `SwiftlyMacZoom`: 0.12 s for the content, and for the page behind on the way back; nothing travels either way.
        let duration = 120.0;
        for t in [0.0, 65.0, duration - 4.0, duration + 2.0] {
            let _ = movie.frame(t);
            let _ = series.frame(t);
            // The way back is the window's: a page never draws a second one.
            assert!(movie.frame_of("back-button").is_none());
            assert!(series.frame_of("back-button").is_none());
            assert_eq!(movie.covers(), t >= duration);
            assert_eq!(series.covers(), t >= duration);
            assert!(movie.below().is_none() && series.below().is_none());
        }
        assert!(movie.back(500.0) && series.back(500.0));
        for t in [500.0, 500.0 + duration / 2.0, 500.0 + duration + 2.0] {
            let _ = movie.frame(t);
            let _ = series.frame(t);
            // Its nodes stay, unseen, until the page behind stands.
            assert_eq!(movie.frame_of("play").is_some(), t < 500.0 + duration);
            assert_eq!(series.frame_of("play").is_some(), t < 500.0 + duration);
        }
    }
}

#[test]
fn the_movies_grid_stays_fixed_under_a_title() {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new(env, Cx::deterministic());
    let mut now = 0.0;
    while now < 400.0 {
        now += STEP;
        let _ = s.frame(now);
    }
    assert!(tap_label(&mut s, &mut now, "Filme"));
    let end = now + 700.0;
    while now < end {
        now += STEP;
        let _ = s.frame(now);
    }
    // On the root page the way back rests at its place, quiet and without a tap.
    let rest = s.top_row_frame_of("top.back.rest").unwrap();
    assert!(s.top_row_frame_of("top.back").is_none());
    let at = open_a_title(&mut s, &mut now);
    let _ = s.frame(at + 50.0);
    let back = s.top_row_frame_of("top.back").unwrap();
    assert_eq!(back, rest);
    for elapsed in [80.0, 180.0, 310.0, 490.0] {
        let _ = s.frame(at + elapsed);
        assert_eq!(s.top_row_frame_of("top.back"), Some(back));
        assert_eq!(s.below_shift(), 0.0);
    }
    assert!(s.back(at + 500.0));
    for elapsed in [530.0, 650.0, 790.0] {
        let _ = s.frame(at + elapsed);
        assert_eq!(s.below_shift(), 0.0);
        // Leaving, the page has already given the way back away; the disc itself never moves.
        assert_eq!(s.top_row_frame_of("top.back.rest"), Some(back));
    }
}

/// The rails that come late fade in with `Reveal` (`SwiftlyMotion.standard`, 0.24 s) once the page stands, never while it opens. The
/// tone never fades: it is away or there (`arrivesStill`, `Shared/BrowseViews.swift:183`). Prints the values per frame.
#[test]
fn the_rails_arrive_after_the_opening_with_reveal_and_the_tone_stands_at_once() {
    use swiftly_desktop::detail_screen::DetailScreen;
    use swiftly_desktop::home_data::Scenario;
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut d = DetailScreen::overlay(env, Cx::deterministic(), Scenario::Loading);
    let _ = d.frame(0.0);
    d.open(0.0);
    let (mut now, mut settled_at) = (0.0, None);
    let mut seen: Vec<(f64, f32, f32)> = Vec::new();
    println!("frame t(ms) covers | mood bottom | Reveal p");
    for i in 0..90 {
        now += STEP;
        if i == 5 {
            // The answer comes while the page is still opening.
            d.vm().send(swiftly_vm::DetailIntent::Load);
            // It comes on a thread of its own, and the page opens in 0.12 s of a clock that does not wait for it.
            let asked = std::time::Instant::now();
            while !d.vm().bottom().ready {
                assert!(asked.elapsed().as_secs() < 10, "no answer");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        let _ = d.frame(now);
        if d.covers() && settled_at.is_none() {
            settled_at = Some(now);
        }
        let (m, b) = d.arrival_alphas();
        let since = settled_at.map_or(0.0, |s| (now - s) / 1000.0);
        println!(
            "{i:>3} {now:>7.1} {} | {m:.3} {b:.3} | {:.3}",
            d.covers(),
            Id::Reveal.curve().progress(since)
        );
        seen.push((now, m, b));
    }
    let settled = settled_at.expect("the push settles");
    assert!(
        seen.iter().all(|(_, m, _)| *m == 0.0 || *m == 1.0),
        "the tone fades"
    );
    // The rails arrive after the opening with Reveal, frame by frame (1/64 steps).
    for (t, _, b) in seen.iter().filter(|(t, ..)| *t > settled) {
        let want = Id::Reveal.curve().progress((t - settled) / 1000.0) as f32;
        assert!(
            (b - want).abs() <= 0.04,
            "rails at {t}: {b} against Reveal {want}"
        );
    }
    assert!(
        seen.iter()
            .filter(|(t, ..)| *t < settled)
            .all(|(_, _, b)| *b == 1.0),
        "the rails are not on screen while the page opens"
    );
    assert!(
        seen.iter().any(|(t, _, b)| *t > settled && *b < 0.5),
        "the rails fade in, no hard swap"
    );
}
