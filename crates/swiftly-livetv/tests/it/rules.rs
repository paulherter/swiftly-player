//! One test per rule of the Live TV plan (G-1, G-3, G-4, G-6, F-2, LT-15).
use swiftly_livetv::geometry::{Step, cell_at, cells, neighbour, update_airing};
use swiftly_livetv::groups::{ALL, FAVOURITES, Listing, build_groups, listing, zap_step};
use swiftly_livetv::now_next::now_next;
use swiftly_livetv::number_entry::{Effect, Event, NumberEntry, TIMEOUT_MS, reduce};
use swiftly_livetv::search::search;
use swiftly_livetv::time::{DAY_MS, FixedOffset, HOUR_MS, MINUTE_MS, ZoneOffset, day_start_in};
use swiftly_livetv::{CellKind, Channel, ChannelId, GuideWindow, Program, TuneRef, UtcMs};

const M: i64 = MINUTE_MS;

fn tune() -> TuneRef {
    TuneRef::Jellyfin {
        item_id: String::new(),
    }
}

fn ch(id: &str, number: &str, name: &str) -> Channel {
    Channel::new(id, number, name, tune())
}

fn prog(id: &str, start_min: i64, end_min: i64) -> Program {
    Program::new(id, "c", start_min * M, end_min * M, &format!("T{id}"))
}

/// 08:17 local at UTC+2 on day 0: window origin 08:00 local.
fn window_at_0817() -> (GuideWindow, FixedOffset) {
    let zone = FixedOffset(120);
    let now = 6 * HOUR_MS + 17 * M;
    (GuideWindow::at(now, &zone), zone)
}

#[test]
fn g1_origin_rounds_down_and_window_covers_day() {
    let (w, _) = window_at_0817();
    assert_eq!(w.origin, 6 * HOUR_MS); // 08:00 local
    assert_eq!(w.end, 22 * HOUR_MS); // end of the local day (24:00 local = 22:00 UTC) beats +12 h
    assert_eq!(w.day_start_local, -2 * HOUR_MS);
    // :30 boundary
    let z = FixedOffset(0);
    assert_eq!(
        GuideWindow::at(10 * HOUR_MS + 44 * M, &z).origin,
        10 * HOUR_MS + 30 * M
    );
    // late evening: +12 h beats the rest of the day
    let late = GuideWindow::at(23 * HOUR_MS + 45 * M, &z);
    assert_eq!(late.origin, 23 * HOUR_MS + 30 * M);
    assert_eq!(late.end, late.origin + 12 * HOUR_MS);
    // other day: origin is the day start, window is that day
    let d = GuideWindow::for_day(3 * DAY_MS + 5 * HOUR_MS, 0, &z);
    assert_eq!((d.origin, d.end), (3 * DAY_MS, 4 * DAY_MS));
}

#[test]
fn g3_clip_overlap_gap_block() {
    let z = FixedOffset(0);
    let w = GuideWindow::at(60 * M, &z); // origin 01:00 .. 24:00 (window shorter than 12 h is impossible here)
    let o = w.origin / M;
    let programs = vec![
        prog("zero", o + 5, o + 5),      // zero length: dropped
        prog("out", o - 100, o - 50),    // before the window: dropped
        prog("a", o - 20, o + 30),       // clipped at the start
        prog("overlap", o + 10, o + 40), // starts before a ends: a ends there, and it ends where b starts
        prog("b", o + 30, o + 60),
        // hole o+60 .. o+90 is a gap
        prog("s1", o + 90, o + 92), // two 2-minute programs: one block at min 5
        prog("s2", o + 92, o + 94),
        prog("long", o + 94, o + 200),
        prog("tail", o + 1300, o + 99999), // clipped at the window end
    ];
    let c = cells(&programs, &w, 5);
    let kinds: Vec<_> = c.iter().map(|x| x.kind.clone()).collect();
    let id = |s: &str| swiftly_livetv::ProgramId(s.to_owned());
    assert_eq!(
        kinds,
        vec![
            CellKind::Program(id("a")),
            CellKind::Program(id("overlap")),
            CellKind::Program(id("b")),
            CellKind::Gap,
            CellKind::Block(vec![id("s1"), id("s2")]),
            CellKind::Program(id("long")),
            CellKind::Gap,
            CellKind::Program(id("tail")),
        ]
    );
    assert!(c[0].clipped_start && !c[0].clipped_end);
    assert!(c[7].clipped_end);
    assert_eq!((c[0].end, c[1].end), (w.origin + 10 * M, w.origin + 30 * M));
    assert_eq!(c[0].start, w.origin);
    assert_eq!(c.last().map(|x| x.end), Some(w.end));
    assert!(
        c.windows(2)
            .all(|p| p[0].end == p[1].start && p[0].end_min == p[1].start_min)
    );
    // a lone short program stays a program; a program-free row is one gap
    let lone = cells(&[prog("x", o + 10, o + 12)], &w, 5);
    assert!(matches!(lone[1].kind, CellKind::Program(_)));
    let empty = cells(&[], &w, 5);
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[0].kind, CellKind::Gap);
    // neighbour and cell_at
    assert_eq!(neighbour(&c, 0, Step::Earlier), None);
    assert_eq!(neighbour(&c, 0, Step::Later), Some(1));
    assert_eq!(cell_at(&c, w.origin + 45 * M), Some(2)); // "b", behind the cell "overlap" now has
    assert_eq!(cell_at(&c, w.end), Some(c.len() - 1));
    assert_eq!(cell_at(&c, w.origin - 1), None);
}

#[test]
fn g3_airing_flag_and_tick() {
    let z = FixedOffset(0);
    let w = GuideWindow::at(2 * HOUR_MS + 10 * M, &z);
    let o = w.origin / M;
    let mut c = cells(&[prog("a", o, o + 30), prog("b", o + 30, o + 60)], &w, 1);
    assert!(c[0].airing || w.now < w.origin + 30 * M);
    update_airing(&mut c, w.origin + 45 * M);
    assert_eq!(c.iter().filter(|x| x.airing).count(), 1);
    assert!(c[1].airing);
    let nn = now_next(
        &ChannelId("c".into()),
        &[prog("a", o, o + 30), prog("b", o + 30, o + 60)],
        w.origin + 15 * M,
    );
    assert_eq!(nn.progress, Some(0.5));
    assert_eq!(nn.next.map(|p| p.id.0), Some("b".to_owned()));
}

#[test]
fn g4_now_line_and_rebase_at_window_end_and_midnight() {
    let z = FixedOffset(0);
    let w = GuideWindow::at(10 * HOUR_MS, &z);
    assert!(w.contains_now());
    assert_eq!(w.rebase(w.end - 1, &z), None);
    let r = w.rebase(w.end, &z);
    assert_eq!(r.map(|x| x.origin), Some(DAY_MS)); // new day, new origin
    // window crossing midnight (started 23:45): rebase at 00:05 although `end` is not reached
    let late = GuideWindow::at(23 * HOUR_MS + 45 * M, &z);
    let r = late.rebase(DAY_MS + 5 * M, &z).expect("day changed");
    assert_eq!(r.origin, DAY_MS);
    assert_eq!(r.day_start_local, DAY_MS);
    // a window for a future day never rebases; the tick only moves `now`
    let future = GuideWindow::for_day(5 * DAY_MS, 10 * HOUR_MS, &z);
    assert_eq!(future.rebase(10 * HOUR_MS, &z), None);
    assert_eq!(w.with_now(11 * HOUR_MS).now, 11 * HOUR_MS);
    assert_eq!(w.with_now(11 * HOUR_MS).origin, w.origin);
}

#[test]
fn g6_ruler_ticks() {
    let (w, zone) = window_at_0817();
    let t = w.ruler(&zone);
    assert_eq!(t.len(), 32); // 08:00 .. 23:30 local
    assert_eq!((t[0].minute, t[0].local_hour, t[0].local_minute), (0, 8, 0));
    assert_eq!(
        (t[1].minute, t[1].local_hour, t[1].local_minute),
        (30, 8, 30)
    );
    assert!(t.windows(2).all(|p| p[1].at - p[0].at == 30 * M));
    assert_eq!(t.last().map(|x| x.at), Some(w.end - 30 * M));
    assert_eq!(w.initial_scroll_minute(), 17);
}

#[test]
fn f2_group_filter_hidden_zap_order_empty_state() {
    let mut a = ch("a", "3", "Alpha");
    a.groups = vec!["news".into()];
    let mut b = ch("b", "1", "Beta");
    b.favourite = true;
    let mut c = ch("c", "2", "Gamma");
    c.hidden = true;
    c.groups = vec!["news".into()];
    let mut d = ch("d", "10", "Delta");
    d.groups = vec!["tag:Docs".into()];
    let chans = vec![a, b, c, d];
    let groups = build_groups(&chans);
    let ids: Vec<&str> = groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, vec![ALL, FAVOURITES, "news", "tag:Docs"]);
    assert_eq!(groups[0].count, 3); // hidden excluded
    assert_eq!(groups[2].count, 1);
    let all = &groups[0];
    // order by number, hidden excluded; favourites first when asked
    assert_eq!(listing(&chans, all, false), Listing::Rows(vec![1, 0, 3]));
    assert_eq!(listing(&chans, all, true), Listing::Rows(vec![1, 0, 3]));
    let mut e = ch("e", "0", "Eps");
    e.favourite = false;
    let mut more = chans.clone();
    more[0].favourite = true; // a (3) and b (1) favourites; d not
    assert_eq!(
        listing(&more, &groups[0], true),
        Listing::Rows(vec![1, 0, 3])
    );
    more[3].favourite = true;
    more[1].favourite = false; // now a(3), d(10) favourites come first
    assert_eq!(
        listing(&more, &groups[0], true),
        Listing::Rows(vec![0, 3, 1])
    );
    assert_eq!(
        listing(&more, &groups[0], false),
        Listing::Rows(vec![1, 0, 3])
    );
    // group filter
    assert_eq!(listing(&chans, &groups[2], false), Listing::Rows(vec![0]));
    // empty group is the empty state
    let mut none = chans.clone();
    for c in &mut none {
        c.favourite = false;
    }
    assert_eq!(listing(&none, &groups[1], false), Listing::Empty);
    // zap order = visible order, wraps, tolerates a current channel outside the list
    let order = vec![
        ChannelId("b".into()),
        ChannelId("a".into()),
        ChannelId("d".into()),
    ];
    let cur = ChannelId("d".into());
    assert_eq!(zap_step(&order, &cur, 1).map(|x| x.0), Some("b".into()));
    assert_eq!(zap_step(&order, &cur, -1).map(|x| x.0), Some("a".into()));
    let gone = ChannelId("c".into());
    assert_eq!(zap_step(&order, &gone, 1).map(|x| x.0), Some("b".into()));
    assert_eq!(zap_step(&order, &gone, -1).map(|x| x.0), Some("d".into()));
    assert_eq!(zap_step(&[], &gone, 1), None);
    let _ = e;
}

#[test]
fn lt19_search_ranks_number_then_name() {
    let chans = vec![
        ch("1", "5", "Das Erste"),
        ch("2", "55", "ZDF"),
        ch("3", "7", "Super 5"),
        {
            let mut h = ch("4", "5.1", "Hidden 5");
            h.hidden = true;
            h
        },
    ];
    // exact number, number prefix, word prefix/substring
    assert_eq!(search(&chans, "5"), vec![0, 1, 2]);
    assert_eq!(search(&chans, "erste"), vec![0]);
    assert_eq!(search(&chans, "ZD"), vec![1]);
    assert_eq!(search(&chans, "zzz"), Vec::<usize>::new());
    assert_eq!(search(&chans, " "), vec![0, 1, 2]);
}

#[test]
fn number_entry() {
    let chans = vec![
        ch("a", "1", "A"),
        ch("b", "12", "B"),
        ch("c", "123", "C"),
        ch("d", "12.1", "D"),
    ];
    let s = NumberEntry::Idle;
    // Tick while idle, a clear while idle: unchanged
    assert_eq!(
        reduce(&s, Event::Tick(10_000), &chans),
        (NumberEntry::Idle, vec![])
    );
    assert_eq!(
        reduce(&s, Event::Clear, &chans),
        (NumberEntry::Idle, vec![])
    );
    let (s, e) = reduce(&s, Event::Digit(1, 1_000), &chans);
    assert_eq!(e, vec![Effect::Show("1".into())]);
    let (s, _) = reduce(&s, Event::Digit(2, 1_400), &chans);
    // too early: nothing happens
    let (s2, e) = reduce(&s, Event::Tick(1_400 + TIMEOUT_MS - 1), &chans);
    assert_eq!((&s2, e), (&s, vec![]));
    // exact match wins over prefix
    let (s3, e) = reduce(&s, Event::Tick(1_400 + TIMEOUT_MS), &chans);
    assert_eq!(s3, NumberEntry::Idle);
    assert_eq!(e, vec![Effect::Hide, Effect::Select(ChannelId("b".into()))]);
    // prefix when nothing is exact
    let (t, _) = reduce(&NumberEntry::Idle, Event::Digit(1, 0), &chans);
    let (t, _) = reduce(&t, Event::Digit(2, 10), &chans);
    let (t, _) = reduce(&t, Event::Digit(3, 20), &chans);
    let (t, _) = reduce(&t, Event::Digit(4, 30), &chans);
    let (_, e) = reduce(&t, Event::Tick(30 + TIMEOUT_MS), &chans);
    assert_eq!(e, vec![Effect::Hide, Effect::NoSuchChannel("1234".into())]);
    // max five digits: the sixth is ignored
    let mut t = NumberEntry::Idle;
    for i in 0..7 {
        t = reduce(&t, Event::Digit(9, i), &chans).0;
    }
    assert_eq!(
        t,
        NumberEntry::Typing {
            digits: "99999".into(),
            since: 4
        }
    );
    // starts-with fallback and clear
    let (t, _) = reduce(
        &NumberEntry::Idle,
        Event::Digit(1, 0),
        &[ch("x", "100", "X")],
    );
    let (_, e) = reduce(&t, Event::Tick(TIMEOUT_MS), &[ch("x", "100", "X")]);
    assert_eq!(e, vec![Effect::Hide, Effect::Select(ChannelId("x".into()))]);
    let (c, e) = reduce(&t, Event::Clear, &chans);
    assert_eq!((c, e), (NumberEntry::Idle, vec![Effect::Hide]));
    // invalid digit is ignored
    assert_eq!(
        reduce(&NumberEntry::Idle, Event::Digit(12, 0), &chans).1,
        vec![]
    );
}

/// Spring forward at 02:00 local on day 10 (offset 0 -> +60), for the day-start rules.
struct Step60(UtcMs);
impl ZoneOffset for Step60 {
    fn offset_minutes(&self, t: UtcMs) -> i32 {
        if t >= self.0 { 60 } else { 0 }
    }
}

#[test]
fn day_start_survives_a_dst_step() {
    let z = Step60(10 * DAY_MS + 2 * HOUR_MS);
    // after the step, the day began at 00:00 UTC (offset was 0 then)
    assert_eq!(day_start_in(&z, 10 * DAY_MS + 5 * HOUR_MS), 10 * DAY_MS);
    // next day starts at 23:00 UTC (offset +60)
    assert_eq!(
        day_start_in(&z, 11 * DAY_MS + 5 * HOUR_MS),
        11 * DAY_MS - HOUR_MS
    );
}
