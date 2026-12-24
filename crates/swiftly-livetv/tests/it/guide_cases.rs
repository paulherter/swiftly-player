//! Guide edge cases from the research of other clients: window boundaries, midnight, overlapping
//! programs, a skewed device clock.
use swiftly_livetv::geometry::cells;
use swiftly_livetv::now_next::now_next;
use swiftly_livetv::time::{FixedOffset, HOUR_MS, MINUTE_MS};
use swiftly_livetv::{CellKind, ChannelId, GuideWindow, Program, ProgramId};

const M: i64 = MINUTE_MS;
const H: i64 = HOUR_MS;

fn prog(id: &str, start: i64, end: i64) -> Program {
    Program::new(id, "c", start, end, &format!("T{id}"))
}

/// 10:00 to 22:00 UTC on day 0 (zone UTC, now 10:05).
fn window() -> GuideWindow {
    let w = GuideWindow::at(10 * H + 5 * M, &FixedOffset(0));
    assert_eq!((w.origin, w.end), (10 * H, 24 * H));
    w
}

fn program_ids(cs: &[swiftly_livetv::GuideCell]) -> Vec<String> {
    cs.iter()
        .filter_map(|c| match &c.kind {
            CellKind::Program(id) => Some(id.0.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_program_ending_exactly_at_the_window_start_is_not_in_the_window() {
    let w = window();
    let out = cells(&[prog("before", 9 * H, 10 * H)], &w, 5);
    assert!(program_ids(&out).is_empty());
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].kind, CellKind::Gap);
}

#[test]
fn a_program_starting_exactly_at_the_window_end_is_not_in_the_window() {
    let w = window();
    let out = cells(&[prog("after", 24 * H, 25 * H)], &w, 5);
    assert!(program_ids(&out).is_empty());
    assert_eq!(out.len(), 1);
}

#[test]
fn a_program_touching_the_window_by_one_millisecond_is_clipped_in() {
    let w = window();
    let out = cells(
        &[prog("a", 9 * H, 10 * H + 1), prog("b", 24 * H - 1, 25 * H)],
        &w,
        0,
    );
    assert_eq!(program_ids(&out), ["a", "b"]);
}

#[test]
fn a_program_longer_than_the_window_is_one_cell_clipped_on_both_sides() {
    let w = window();
    let out = cells(&[prog("filler", 2 * H, 40 * H)], &w, 5);
    assert_eq!(out.len(), 1);
    let c = &out[0];
    assert_eq!(c.kind, CellKind::Program(ProgramId("filler".into())));
    assert!(c.clipped_start && c.clipped_end);
    assert_eq!((c.start, c.end), (w.origin, w.end));
    assert_eq!((c.start_min, c.end_min), (0, w.minutes()));
}

#[test]
fn a_program_crossing_midnight_shows_clipped_in_both_day_tabs() {
    let zone = FixedOffset(120);
    let day1 = 3 * 24 * H - 2 * H; // local midnight of one day at UTC+2
    let day2 = day1 + 24 * H;
    let movie = prog("movie", day2 - 90 * M, day2 + 60 * M);
    let now = day1 + 12 * H;
    let w1 = GuideWindow::for_day(day1, now, &zone);
    let w2 = GuideWindow::for_day(day2, now, &zone);

    let first = cells(std::slice::from_ref(&movie), &w1, 5);
    let last = first.last().expect("cell");
    assert_eq!(last.kind, CellKind::Program(ProgramId("movie".into())));
    assert!(!last.clipped_start && last.clipped_end);
    assert_eq!(last.end, w1.end);

    let second = cells(std::slice::from_ref(&movie), &w2, 5);
    let head = &second[0];
    assert_eq!(head.kind, CellKind::Program(ProgramId("movie".into())));
    assert!(head.clipped_start && !head.clipped_end);
    assert_eq!((head.start, head.end), (w2.origin, day2 + 60 * M));
    // once per tab
    assert_eq!(program_ids(&first), ["movie"]);
    assert_eq!(program_ids(&second), ["movie"]);
}

fn nn(programs: &[Program], now: i64) -> swiftly_livetv::NowNext {
    now_next(&ChannelId("c".into()), programs, now)
}

#[test]
fn of_two_overlapping_programs_the_one_that_started_latest_is_now() {
    let ps = [prog("long", 0, 3 * H), prog("late", H, 2 * H)];
    let r = nn(&ps, 90 * M);
    assert_eq!(r.now.expect("now").id.0, "late");
    // once "late" is over, "long" is still airing
    let r = nn(&ps, 150 * M);
    assert_eq!(r.now.expect("now").id.0, "long");
}

#[test]
fn next_after_overlapping_programs_starts_at_or_after_the_end_of_now() {
    let ps = [
        prog("a", 0, 2 * H),
        prog("b", H, 3 * H),
        prog("c", 3 * H, 4 * H),
    ];
    let r = nn(&ps, 90 * M);
    assert_eq!(r.now.expect("now").id.0, "b");
    assert_eq!(r.next.expect("next").id.0, "c");
}

#[test]
fn in_a_gap_now_is_none_and_next_is_the_next_start() {
    let ps = [prog("a", 0, H), prog("b", 2 * H, 3 * H)];
    let r = nn(&ps, 90 * M);
    assert!(r.now.is_none() && r.progress.is_none());
    assert_eq!(r.next.expect("next").id.0, "b");
}

#[test]
fn progress_runs_from_zero_to_one() {
    let ps = [prog("a", 0, H)];
    assert_eq!(nn(&ps, 0).progress, Some(0.0));
    assert_eq!(nn(&ps, 30 * M).progress, Some(0.5));
    assert!(nn(&ps, H - 1).progress.expect("p") < 1.0);
    assert_eq!(nn(&ps, H).progress, None);
}

#[test]
fn a_device_clock_far_outside_every_program_clamps_and_shows_nothing_airing() {
    let zone = FixedOffset(0);
    let w = window();
    let ps = [prog("a", 10 * H, 11 * H), prog("b", 11 * H, 12 * H)];
    for skew in [-400 * 24 * H, -H, 30 * 24 * H, i64::MAX / 4] {
        let skewed = w.with_now(10 * H + skew);
        let min = skewed.initial_scroll_minute();
        assert!(min <= skewed.minutes());
        assert_eq!(skewed.contains_now(), (0..12 * H).contains(&skew));
        let out = cells(&ps, &skewed, 5);
        if !skewed.contains_now() {
            assert!(out.iter().all(|c| !c.airing));
            let r = nn(&ps, 10 * H + skew);
            assert!(r.now.is_none());
        }
        // a rebase from a wild clock never panics and lands on a valid window
        if let Some(n) = skewed.rebase(10 * H + skew, &zone) {
            assert!(n.origin <= n.end);
        }
    }
}

/// The programs of the cells as `(id, start, end)` in minutes from the window's origin; `None` is a gap.
fn spans(programs: &[Program]) -> Vec<(Option<String>, i64, i64)> {
    let w = window();
    cells(programs, &w, 5)
        .iter()
        .filter(|c| c.start < w.origin + 4 * H)
        .map(|c| {
            let id = match &c.kind {
                CellKind::Program(id) => Some(id.0.clone()),
                CellKind::Gap => None,
                CellKind::Block(ids) => panic!("no block expected: {ids:?}"),
            };
            let min = |t: i64| (t - w.origin) / M;
            (id, min(c.start), min(c.end).min(240))
        })
        .collect()
}

fn span(id: &str, start: i64, end: i64) -> (Option<String>, i64, i64) {
    ((!id.is_empty()).then(|| id.to_owned()), start, end)
}

/// Minutes from the window's origin.
fn at(id: &str, start: i64, end: i64) -> Program {
    prog(id, 10 * H + start * M, 10 * H + end * M)
}

/// F-214, channel 103 of the test server: 01:30 to 02:00 and 01:50 to 02:30. The second one was missing from the grid while the
/// first one's cell showed its time left.
#[test]
fn a_program_that_starts_before_the_last_one_ends_gets_its_cell() {
    let ps = [at("13", 0, 30), at("14", 20, 60), at("15", 60, 240)];
    assert_eq!(
        spans(&ps),
        [span("13", 0, 20), span("14", 20, 60), span("15", 60, 240)]
    );
    // The channel list says the same: what is on, until when, and what comes next.
    let r = nn(&ps, 10 * H + 10 * M);
    let (now, next) = (r.now.expect("now"), r.next.expect("next"));
    assert_eq!((now.id.0.as_str(), now.end), ("13", 10 * H + 20 * M));
    assert_eq!((next.id.0.as_str(), next.start), ("14", 10 * H + 20 * M));
    assert_eq!(r.progress, Some(0.5));
    let r = nn(&ps, 10 * H + 25 * M);
    assert_eq!(r.now.expect("now").id.0, "14");
    assert_eq!(r.next.expect("next").id.0, "15");
}

#[test]
fn a_program_inside_a_longer_one_interrupts_it() {
    let ps = [at("long", 0, 240), at("in", 60, 90)];
    assert_eq!(
        spans(&ps),
        [
            span("long", 0, 60),
            span("in", 60, 90),
            span("long", 90, 240)
        ]
    );
    let r = nn(&ps, 10 * H + 70 * M);
    let next = r.next.expect("next");
    assert_eq!((next.id.0.as_str(), next.start), ("long", 10 * H + 90 * M));
}

#[test]
fn of_programs_with_the_same_start_the_shorter_comes_first() {
    for ps in [
        [at("long", 0, 240), at("short", 0, 30)],
        [at("short", 0, 30), at("long", 0, 240)],
    ] {
        assert_eq!(spans(&ps), [span("short", 0, 30), span("long", 30, 240)]);
        assert_eq!(nn(&ps, 10 * H + 5 * M).now.expect("now").id.0, "short");
    }
}

#[test]
fn the_same_time_twice_is_one_cell_whatever_the_order() {
    for ps in [
        [at("a", 0, 240), at("b", 0, 240)],
        [at("b", 0, 240), at("a", 0, 240)],
    ] {
        assert_eq!(spans(&ps), [span("a", 0, 240)]);
        assert_eq!(nn(&ps, 10 * H + 5 * M).now.expect("now").id.0, "a");
    }
}

#[test]
fn an_overlap_leaves_no_sliver() {
    let s = 1_000;
    // The first one is there for 20 seconds, the outer one comes back for 30.
    let ps = [
        prog("a", 10 * H, 12 * H + 30 * s),
        prog("b", 10 * H + 20 * s, 12 * H),
        prog("c", 12 * H + 30 * s, 24 * H),
    ];
    assert_eq!(
        spans(&ps),
        [span("b", 0, 120), span("c", 120, 240)],
        "no cell under a minute"
    );
    assert_eq!(nn(&ps, 10 * H + 10 * s).now.expect("now").id.0, "b");
    assert_eq!(nn(&ps, 12 * H + 10 * s).now.expect("now").id.0, "b");
}
