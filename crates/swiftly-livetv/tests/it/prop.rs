//! Property tests: cells, channel numbers, day starts.
use proptest::prelude::*;
use swiftly_livetv::geometry::{cell_at, cells};
use swiftly_livetv::now_next::now_next;
use swiftly_livetv::time::{
    DAY_MS, FixedOffset, HOUR_MS, MINUTE_MS, ZoneOffset, day_start_in, day_start_local,
};
use swiftly_livetv::{CellKind, ChannelId, ChannelNumber, GuideWindow, Program, UtcMs};

const M: i64 = MINUTE_MS;

fn programs() -> impl Strategy<Value = Vec<Program>> {
    // start/end in seconds around the window; overlaps, zero and negative lengths included
    prop::collection::vec((-3_000i64..60_000, -600i64..8_000), 0..40).prop_map(|v| {
        v.into_iter()
            .enumerate()
            .map(|(i, (s, len))| {
                Program::new(&format!("p{i}"), "c", s * 1_000, (s + len) * 1_000, "T")
            })
            .collect()
    })
}

proptest! {
    #[test]
    fn cells_tile_the_window(progs in programs(), min in 0u32..30, offset in -720i32..=840) {
        let w = GuideWindow::at(20 * HOUR_MS, &FixedOffset(offset));
        let c = cells(&progs, &w, min);
        prop_assert!(!c.is_empty());
        prop_assert_eq!(c[0].start, w.origin);
        prop_assert_eq!(c[c.len() - 1].end, w.end);
        prop_assert_eq!(c[0].start_min, 0);
        prop_assert_eq!(c[c.len() - 1].end_min, w.minutes());
        for pair in c.windows(2) {
            prop_assert_eq!(pair[0].end, pair[1].start);
            prop_assert_eq!(pair[0].end_min, pair[1].start_min);
        }
        for cell in &c {
            prop_assert!(cell.end > cell.start);
            if cell.kind == CellKind::Gap {
                prop_assert!(cell.end - cell.start >= M);
            }
            if let CellKind::Block(ids) = &cell.kind {
                prop_assert!(ids.len() >= 2);
                for id in ids {
                    let p = progs.iter().find(|p| p.id == *id).expect("block id exists");
                    let dur = p.end.min(w.end) - p.start.max(w.origin);
                    prop_assert!(dur < i64::from(min) * M);
                }
            }
        }
    }

    /// The grid and the channel list show the same program at every moment, until the same time.
    #[test]
    fn the_grid_and_the_list_agree(progs in programs(), at in 0i64..60_000) {
        let w = GuideWindow::at(20 * HOUR_MS, &FixedOffset(0));
        let t = w.origin + at * 1_000;
        prop_assume!(t < w.end);
        let nn = now_next(&ChannelId("c".into()), &progs, t);
        let c = cells(&progs, &w, 0);
        let cell = &c[cell_at(&c, t).expect("the cells cover the window")];
        match (&cell.kind, &nn.now) {
            (CellKind::Program(id), Some(p)) => {
                prop_assert_eq!(id, &p.id);
                // A cell takes in a hole of up to a minute, and the window cuts it.
                prop_assert!((cell.end - p.end.min(w.end)).abs() < M);
            }
            // The hole the cell took in.
            (CellKind::Program(_), None) => {}
            (CellKind::Gap, now) => prop_assert!(now.is_none()),
            (kind, _) => prop_assert!(false, "{:?}", kind),
        }
        if let (Some(now), Some(next)) = (&nn.now, &nn.next) {
            prop_assert!(now.start <= t && t < now.end && next.start >= now.end && next.end > next.start);
        }
    }

    #[test]
    fn channel_number_total_and_stable(a in "[0-9a-zA-Z. ]{0,8}", b in "[0-9a-zA-Z. ]{0,8}", c in "[0-9a-zA-Z. ]{0,8}") {
        let (x, y, z) = (ChannelNumber::parse(&a), ChannelNumber::parse(&b), ChannelNumber::parse(&c));
        prop_assert_eq!(ChannelNumber::parse(&x.text), x.clone()); // idempotent
        prop_assert_eq!(x.cmp(&y), y.cmp(&x).reverse()); // antisymmetric
        if x <= y && y <= z {
            prop_assert!(x <= z); // transitive
        }
        let mut v = vec![x.clone(), y.clone(), z.clone()];
        let mut w = vec![z, x, y];
        v.sort();
        w.sort();
        prop_assert_eq!(v, w);
    }

    #[test]
    fn day_start_round_trip(t in -10_000_000_000_000i64..10_000_000_000_000, off in -720i32..=840) {
        let s = day_start_local(t, off);
        prop_assert!(s <= t && t - s < DAY_MS);
        prop_assert_eq!((s + i64::from(off) * M).rem_euclid(DAY_MS), 0);
        prop_assert_eq!(day_start_local(s, off), s);
        prop_assert_eq!(day_start_in(&FixedOffset(off), t), s);
    }

    #[test]
    fn day_start_with_a_dst_step(step_h in 0i64..(24 * 40), t_h in 0i64..(24 * 40), off in -720i32..=780, delta in prop::sample::select(vec![-60i32, 60])) {
        struct Z(UtcMs, i32, i32);
        impl ZoneOffset for Z {
            fn offset_minutes(&self, t: UtcMs) -> i32 { if t >= self.0 { self.2 } else { self.1 } }
        }
        let z = Z(step_h * HOUR_MS, off, off + delta);
        let t = t_h * HOUR_MS + 17 * M;
        let s = day_start_in(&z, t);
        prop_assert!(s <= t);
        prop_assert!(t - s < DAY_MS + HOUR_MS);
        // idempotent: the start of the day containing the start is itself
        prop_assert_eq!(day_start_in(&z, s), s);
    }
}
