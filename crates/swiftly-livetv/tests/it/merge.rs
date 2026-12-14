//! Merge of fetched programs into the stored guide (CORE-PLAN section 3, B4).
use proptest::prelude::*;
use swiftly_livetv::merge::{Stored, group_by_channel, merge, plex_program_id};
use swiftly_livetv::{ChannelId, Program};

const H: i64 = 3_600_000;

fn p(id: &str, ch: &str, s: i64, e: i64) -> Program {
    Program::new(id, ch, s, e, id)
}
fn stored(p: Program, generation: u64) -> Stored {
    Stored {
        program: p,
        generation,
    }
}
fn cid(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}
fn ids(v: &[Stored]) -> Vec<(&str, &str, u64)> {
    v.iter()
        .map(|s| {
            (
                s.program.channel.0.as_str(),
                s.program.id.0.as_str(),
                s.generation,
            )
        })
        .collect()
}

#[test]
fn newer_generation_replaces_overlapping_older_rows_only() {
    let existing = vec![
        stored(p("old", "a", 0, H), 1),
        stored(p("outside", "a", 5 * H, 6 * H), 1),
        stored(p("other-channel", "b", 0, H), 1),
    ];
    let incoming = vec![p("new", "a", 0, 2 * H)];
    let out = merge(existing, &incoming, &[cid("a")], 0, 2 * H, 2);
    assert_eq!(
        ids(&out),
        vec![
            ("a", "new", 2),
            ("a", "outside", 1),
            ("b", "other-channel", 1)
        ]
    );
}

#[test]
fn channel_in_request_without_incoming_loses_its_older_programs() {
    let existing = vec![stored(p("old", "a", 0, H), 1)];
    let out = merge(existing, &[], &[cid("a")], 0, 2 * H, 2);
    assert!(out.is_empty());
}

#[test]
fn a_channel_missing_from_a_non_empty_answer_loses_its_programs_in_the_window() {
    // Plex grid: the answer lists the channels that have programs; the others have none.
    let existing = vec![
        stored(p("old-a", "a", 0, H), 1),
        stored(p("far-a", "a", 5 * H, 6 * H), 1),
        stored(p("old-b", "b", 0, H), 1),
    ];
    let incoming = vec![p("new-b", "b", 0, H)];
    let out = merge(existing, &incoming, &[cid("a"), cid("b")], 0, 2 * H, 2);
    assert_eq!(ids(&out), vec![("a", "far-a", 1), ("b", "new-b", 2)]);
}

#[test]
fn incoming_for_channels_outside_the_request_is_ignored() {
    let out = merge(vec![], &[p("x", "zzz", 0, H)], &[cid("a")], 0, 2 * H, 1);
    assert!(out.is_empty());
}

#[test]
fn invalid_programs_are_dropped_and_duplicates_collapse() {
    let incoming = vec![p("bad", "a", H, H), p("d", "a", 0, H), p("d", "a", 0, H)];
    let out = merge(vec![], &incoming, &[cid("a")], 0, 2 * H, 1);
    assert_eq!(ids(&out), vec![("a", "d", 1)]);
}

#[test]
fn plex_grid_is_grouped_by_channel_and_ids_are_per_airing() {
    assert_ne!(plex_program_id("77", 1000), plex_program_id("77", 2000));
    assert_eq!(plex_program_id("77", 1000).0, "77@1000");
    let grid = vec![
        Program::new("1", "c2", 0, H, "x"),
        Program::new("2", "c1", 0, H, "y"),
        Program::new("3", "c2", H, 2 * H, "z"),
    ];
    let g = group_by_channel(&grid);
    assert_eq!(g.len(), 2);
    assert_eq!(g[&cid("c2")].len(), 2);
    // A channel missing from the grid stays a channel with no programs: the merge empties it.
    let existing = vec![stored(p("old", "c3", 0, H), 1)];
    let out = merge(
        existing,
        &grid,
        &[cid("c1"), cid("c2"), cid("c3")],
        0,
        2 * H,
        2,
    );
    assert_eq!(ids(&out).iter().filter(|r| r.0 == "c3").count(), 0);
    assert_eq!(out.len(), 3);
}

fn arb_programs() -> impl Strategy<Value = Vec<Program>> {
    prop::collection::vec((0usize..3, 0usize..6, -2i64..30, -1i64..6, 0u8..3), 0..25).prop_map(
        |v| {
            v.into_iter()
                .map(|(c, i, s, len, variant)| {
                    // Same key may appear with different content: conflicts must resolve the same way.
                    let mut pr = Program::new(
                        &format!("p{i}"),
                        &format!("c{c}"),
                        s * H / 4,
                        (s + len) * H / 4,
                        "T",
                    );
                    pr.title = format!("T{variant}");
                    pr
                })
                .collect()
        },
    )
}

fn arb_stored() -> impl Strategy<Value = Vec<Stored>> {
    (arb_programs(), 0u64..4).prop_map(|(v, g)| {
        v.into_iter()
            .enumerate()
            .map(|(i, p)| stored(p, g + (i as u64 % 2)))
            .collect()
    })
}

fn request() -> Vec<ChannelId> {
    vec![cid("c0"), cid("c1"), cid("c2")]
}

proptest! {
    #[test]
    fn merge_is_idempotent(s in arb_stored(), x in arb_programs(), g in 1u64..6) {
        let once = merge(s, &x, &request(), 0, 5 * H, g);
        let twice = merge(once.clone(), &x, &request(), 0, 5 * H, g);
        prop_assert_eq!(once, twice);
    }

    #[test]
    fn merge_is_order_independent(s in arb_stored(), a in arb_programs(), b in arb_programs(), g in 1u64..6) {
        let ab = merge(merge(s.clone(), &a, &request(), 0, 5 * H, g), &b, &request(), 0, 5 * H, g);
        let ba = merge(merge(s, &b, &request(), 0, 5 * H, g), &a, &request(), 0, 5 * H, g);
        prop_assert_eq!(ab, ba);
    }

    #[test]
    fn merge_output_is_sorted_unique_and_valid(s in arb_stored(), x in arb_programs(), g in 1u64..6) {
        let out = merge(s, &x, &request(), 0, 5 * H, g);
        for w in out.windows(2) {
            let a = (&w[0].program.channel, w[0].program.start, &w[0].program.id);
            let b = (&w[1].program.channel, w[1].program.start, &w[1].program.id);
            prop_assert!(a < b);
        }
        prop_assert!(out.iter().all(|r| r.program.is_valid()));
    }
}
