//! The guide tables (B2): channels, programs by range, slots, eviction, pruning.
use rusqlite::Connection;
use swiftly_livetv::{Channel, ChannelId, Program, TuneRef};

use crate::livetv_tables::{
    LIVETV_SCHEMA, SLOT_MS, channels, evict, mark_slots, max_generation, now_next, programs,
    prune_before, put_channels, put_programs, scope_bytes, slot_state,
};

const H: i64 = 3_600_000;
const S: &str = "srv|u1";

fn db() -> Connection {
    let c = Connection::open_in_memory().expect("db");
    c.execute_batch(LIVETV_SCHEMA).expect("schema");
    c
}
fn cid(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}
fn ch(id: &str, number: &str, name: &str) -> Channel {
    Channel::new(
        id,
        number,
        name,
        TuneRef::Jellyfin {
            item_id: id.to_owned(),
        },
    )
}
fn p(id: &str, c: &str, s: i64, e: i64) -> Program {
    Program::new(id, c, s, e, id)
}
fn prog_ids(v: &[Program]) -> Vec<String> {
    v.iter()
        .map(|p| format!("{}:{}", p.channel.0, p.id.0))
        .collect()
}
fn count(c: &Connection, table: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .expect("count")
}

#[test]
fn channels_round_trip_in_number_order_and_replace_drops_the_absent() {
    let c = db();
    put_channels(
        &c,
        S,
        &[
            ch("c10", "10", "Ten"),
            ch("c2", "2", "Two"),
            ch("c12", "12.1", "Twelve"),
            ch("cs", "S4", "Sport"),
        ],
        1.0,
    )
    .expect("put");
    let ids: Vec<String> = channels(&c, S)
        .expect("read")
        .iter()
        .map(|x| x.id.0.clone())
        .collect();
    assert_eq!(ids, ["c2", "c10", "c12", "cs"]);
    put_programs(
        &c,
        S,
        1,
        &[cid("c2"), cid("c10")],
        0,
        H,
        &[p("a", "c2", 0, H), p("b", "c10", 0, H)],
    )
    .expect("programs");
    mark_slots(&c, S, &[cid("c2"), cid("c10")], 0, H, 1, 1.0).expect("slots");
    put_channels(&c, S, &[ch("c10", "10", "Ten")], 2.0).expect("replace");
    assert_eq!(channels(&c, S).expect("read").len(), 1);
    assert_eq!(
        prog_ids(&programs(&c, S, &[cid("c2"), cid("c10")], 0, H).expect("p")),
        ["c10:b"]
    );
    assert_eq!(count(&c, "livetv_slot"), 2, "two slots of c10 remain");
    assert!(channels(&c, "other|scope").expect("read").is_empty());
}

#[test]
fn programs_by_range_overlap_with_exclusive_edges() {
    let c = db();
    let ids = [cid("a"), cid("b")];
    put_programs(
        &c,
        S,
        1,
        &ids,
        0,
        10 * H,
        &[
            p("before", "a", 0, H),
            p("edge-in", "a", H, 2 * H),
            p("mid", "a", 2 * H, 3 * H),
            p("edge-out", "a", 3 * H, 4 * H),
            p("other", "b", 2 * H, 3 * H),
        ],
    )
    .expect("put");
    let got = programs(&c, S, &ids, H, 3 * H).expect("read");
    assert_eq!(prog_ids(&got), ["a:edge-in", "a:mid", "b:other"]);
    let got = programs(&c, S, &[cid("a")], 2 * H + 1, 2 * H + 2).expect("read");
    assert_eq!(prog_ids(&got), ["a:mid"]);
    assert!(programs(&c, S, &[], 0, H).expect("read").is_empty());
}

#[test]
fn a_newer_fetch_replaces_and_a_channel_missing_from_a_global_grid_empties() {
    let c = db();
    let all = [cid("a"), cid("b"), cid("c")];
    put_programs(
        &c,
        S,
        1,
        &all,
        0,
        4 * H,
        &[p("x", "a", 0, H), p("y", "b", 0, H), p("z", "c", 0, H)],
    )
    .expect("1");
    // Plex: one grid for every channel; "c" is not in it.
    put_programs(
        &c,
        S,
        2,
        &all,
        0,
        4 * H,
        &[p("x2", "a", 0, 2 * H), p("y", "b", 0, H)],
    )
    .expect("2");
    let got = programs(&c, S, &all, 0, 4 * H).expect("read");
    assert_eq!(prog_ids(&got), ["a:x2", "b:y"]);
    assert_eq!(max_generation(&c, S).expect("gen"), 2);
}

#[test]
fn slots_are_missing_until_marked_and_go_stale_after_the_ttl() {
    let c = db();
    let ids = [cid("a"), cid("b")];
    mark_slots(&c, S, &[cid("a")], SLOT_MS, 3 * SLOT_MS, 3, 1000.0).expect("mark");
    let st = slot_state(&c, S, &ids, 0, 4 * SLOT_MS, 1500.0, 900.0).expect("state");
    assert_eq!(st.len(), 8, "one entry per channel and slot");
    let a: Vec<Option<(f64, u64, bool)>> = st
        .iter()
        .filter(|s| s.channel.0 == "a")
        .map(|s| s.fetched.map(|f| (f, s.generation, s.fresh)))
        .collect();
    assert_eq!(
        a,
        [None, Some((1000.0, 3, true)), Some((1000.0, 3, true)), None]
    );
    assert!(
        st.iter()
            .filter(|s| s.channel.0 == "b")
            .all(|s| s.fetched.is_none())
    );
    let st = slot_state(&c, S, &[cid("a")], SLOT_MS, 2 * SLOT_MS, 1901.0, 900.0).expect("state");
    assert_eq!(st[0].fetched, Some(1000.0));
    assert!(!st[0].fresh, "older than 15 min renders but is stale");
}

#[test]
fn evict_takes_the_oldest_slots_first_and_never_the_current_window() {
    let c = db();
    let ids = [cid("a")];
    put_channels(&c, S, &[ch("a", "1", "A")], 1.0).expect("channels");
    for (i, fetched) in [(0i64, 1.0), (1, 2.0), (2, 3.0), (3, 4.0)] {
        let (from, to) = (i * 4 * H, (i + 1) * 4 * H);
        let progs: Vec<Program> = (0..8)
            .map(|k| {
                let mut x = p(
                    &format!("p{i}-{k}"),
                    "a",
                    from + k * H / 2,
                    from + (k + 1) * H / 2,
                );
                x.overview = Some("x".repeat(300));
                x
            })
            .collect();
        put_programs(&c, S, 1, &ids, from, to, &progs).expect("put");
        mark_slots(&c, S, &ids, from, to, 1, fetched).expect("mark");
    }
    let full = scope_bytes(&c, S).expect("bytes");
    // Keep the third block (the "current window"): evict down to about half.
    let after = evict(&c, S, full / 2, 8 * H, 12 * H).expect("evict");
    assert!(after <= full / 2, "{after} > {}", full / 2);
    let left = programs(&c, S, &ids, 0, 16 * H).expect("read");
    assert!(
        left.iter().any(|x| x.id.0.starts_with("p2-")),
        "current window stays"
    );
    assert!(
        !left.iter().any(|x| x.id.0.starts_with("p0-")),
        "oldest goes first"
    );
    // A budget of zero still keeps the protected window.
    evict(&c, S, 0, 8 * H, 12 * H).expect("evict");
    let left = programs(&c, S, &ids, 0, 16 * H).expect("read");
    assert!(!left.is_empty() && left.iter().all(|x| x.id.0.starts_with("p2-")));
}

#[test]
fn evict_drops_programs_of_channels_that_left_the_list() {
    let c = db();
    put_channels(&c, S, &[ch("a", "1", "A")], 1.0).expect("ch");
    put_programs(&c, S, 1, &[cid("a")], 0, H, &[p("x", "a", 0, H)]).expect("put");
    // A leftover of a channel that is not in the list any more (written by a racing refresh).
    c.execute(
        "INSERT INTO livetv_program VALUES(?1,'gone','g',0,1,x'7b7d',1)",
        rusqlite::params![S],
    )
    .expect("orphan");
    evict(&c, S, 1, 100 * H, 101 * H).expect("evict");
    assert_eq!(count(&c, "livetv_program"), 1);
}

#[test]
fn prune_removes_what_ended_before_the_cutoff() {
    let c = db();
    let ids = [cid("a")];
    put_programs(
        &c,
        S,
        1,
        &ids,
        0,
        10 * H,
        &[
            p("old", "a", 0, H),
            p("edge", "a", H, 2 * H),
            p("new", "a", 2 * H, 3 * H),
        ],
    )
    .expect("put");
    mark_slots(&c, S, &ids, 0, 4 * H, 1, 1.0).expect("mark");
    prune_before(&c, S, 2 * H).expect("prune");
    assert_eq!(
        prog_ids(&programs(&c, S, &ids, 0, 10 * H).expect("read")),
        ["a:new"]
    );
    let st = slot_state(&c, S, &ids, 0, 4 * H, 1.0, 900.0).expect("st");
    assert!(
        st[..4].iter().all(|s| s.fetched.is_none()),
        "slots before the cutoff are gone"
    );
    assert!(st[4..].iter().all(|s| s.fetched.is_some()));
}

#[test]
fn now_next_per_channel_from_the_stored_programs() {
    let c = db();
    let ids = [cid("a"), cid("b")];
    put_programs(
        &c,
        S,
        1,
        &ids,
        0,
        10 * H,
        &[
            p("n", "a", 0, 2 * H),
            p("x", "a", 2 * H, 3 * H),
            p("q", "b", 5 * H, 6 * H),
        ],
    )
    .expect("put");
    let nn = now_next(&c, S, &ids, H).expect("nn");
    assert_eq!(nn.len(), 2);
    assert_eq!(nn[0].now.as_ref().map(|x| x.id.0.as_str()), Some("n"));
    assert_eq!(nn[0].next.as_ref().map(|x| x.id.0.as_str()), Some("x"));
    assert!(nn[1].now.is_none());
    assert_eq!(nn[1].next.as_ref().map(|x| x.id.0.as_str()), Some("q"));
}
