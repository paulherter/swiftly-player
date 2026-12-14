//! `EpgCache` (B3): generations (G-5), TTL, offline, day change, budget, scope drop.
use std::sync::{Arc, Mutex};

use swiftly_livetv::{Channel, ChannelId, Program, TuneRef};

use super::*;
use crate::epg_cache::{EpgCache, PutOutcome, TTL_SECS};

const H: i64 = 3_600_000;
const T0: f64 = 1_000_000.0; // seconds; "now" is T0 * 1000 ms

fn clock() -> (Arc<Mutex<f64>>, CacheConfig) {
    let now = Arc::new(Mutex::new(T0));
    let n = Arc::clone(&now);
    let config = CacheConfig {
        now: Arc::new(move || *n.lock().expect("clock")),
        ..CacheConfig::default()
    };
    (now, config)
}
fn epg() -> (EpgCache, Arc<Mutex<f64>>) {
    let (now, config) = clock();
    (
        EpgCache::new(EntityCache::in_memory(config).expect("cache")),
        now,
    )
}
fn scope() -> Scope {
    Scope::new("https://jf.test", "u1")
}
fn cid(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}
fn p(id: &str, c: &str, s: i64, e: i64) -> Program {
    Program::new(id, c, s, e, id)
}
fn names(v: &[Program]) -> Vec<&str> {
    v.iter().map(|p| p.id.0.as_str()).collect()
}
const NOW_MS: i64 = (T0 as i64) * 1000;

#[test]
fn g5_a_response_of_an_older_generation_is_dropped() {
    let (e, _) = epg();
    let a = [cid("a")];
    let first = e.begin_refresh(&scope());
    let second = e.begin_refresh(&scope());
    assert!(second.generation() > first.generation());
    let out = e
        .put_programs(
            &first,
            &a,
            NOW_MS,
            NOW_MS + H,
            &[p("late", "a", NOW_MS, NOW_MS + H)],
        )
        .expect("put");
    assert_eq!(out, PutOutcome::Dropped);
    assert!(e.programs(&scope(), &a, NOW_MS, NOW_MS + H).is_empty());
    let out = e
        .put_programs(
            &second,
            &a,
            NOW_MS,
            NOW_MS + H,
            &[p("fresh", "a", NOW_MS, NOW_MS + H)],
        )
        .expect("put");
    assert_eq!(out, PutOutcome::Stored);
    assert_eq!(
        names(&e.programs(&scope(), &a, NOW_MS, NOW_MS + H)),
        ["fresh"]
    );
}

#[test]
fn g5_slots_are_fresh_for_15_minutes_then_stale_but_still_there() {
    let (e, now) = epg();
    let a = [cid("a")];
    let t = e.begin_refresh(&scope());
    e.put_programs(
        &t,
        &a,
        NOW_MS,
        NOW_MS + H,
        &[p("x", "a", NOW_MS, NOW_MS + H)],
    )
    .expect("put");
    let state = |e: &EpgCache| e.slot_state(&scope(), &a, NOW_MS, NOW_MS + H);
    assert!(state(&e).iter().all(|s| s.fresh && s.fetched.is_some()));
    *now.lock().expect("clock") = T0 + TTL_SECS - 1.0;
    assert!(state(&e).iter().all(|s| s.fresh));
    *now.lock().expect("clock") = T0 + TTL_SECS + 1.0;
    let st = state(&e);
    assert!(st.iter().all(|s| !s.fresh && s.fetched.is_some()));
    assert_eq!(
        e.programs(&scope(), &a, NOW_MS, NOW_MS + H).len(),
        1,
        "stale still renders"
    );
    // A slot never fetched is a skeleton, not "no data".
    let st = e.slot_state(&scope(), &a, NOW_MS + 5 * H, NOW_MS + 6 * H);
    assert!(st.iter().all(|s| s.fetched.is_none()));
}

#[test]
fn g5_generation_counter_continues_after_a_restart() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    let a = [cid("a")];
    let g1 = {
        let (_, config) = clock();
        let e = EpgCache::new(EntityCache::open(&path, config).expect("open"));
        e.begin_refresh(&scope());
        let t = e.begin_refresh(&scope());
        e.put_programs(
            &t,
            &a,
            NOW_MS,
            NOW_MS + H,
            &[p("x", "a", NOW_MS, NOW_MS + H)],
        )
        .expect("put");
        t.generation()
    };
    let (_, config) = clock();
    let e = EpgCache::new(EntityCache::open(&path, config).expect("reopen"));
    let t = e.begin_refresh(&scope());
    assert!(t.generation() > g1, "a restart must not reuse generations");
    e.put_programs(
        &t,
        &a,
        NOW_MS,
        NOW_MS + H,
        &[p("y", "a", NOW_MS, NOW_MS + H)],
    )
    .expect("put");
    assert_eq!(
        names(&e.programs(&scope(), &a, NOW_MS, NOW_MS + H)),
        ["y"],
        "the newer refresh replaced the old row"
    );
}

#[test]
fn g5_offline_reads_work_and_writes_are_skipped() {
    let (e, _) = epg();
    let a = [cid("a")];
    let t = e.begin_refresh(&scope());
    e.put_programs(
        &t,
        &a,
        NOW_MS,
        NOW_MS + H,
        &[p("x", "a", NOW_MS, NOW_MS + H)],
    )
    .expect("put");
    e.set_offline(true);
    let t2 = e.begin_refresh(&scope());
    let out = e
        .put_programs(
            &t2,
            &a,
            NOW_MS,
            NOW_MS + H,
            &[p("y", "a", NOW_MS, NOW_MS + H)],
        )
        .expect("put");
    assert_eq!(out, PutOutcome::Offline);
    assert_eq!(names(&e.programs(&scope(), &a, NOW_MS, NOW_MS + H)), ["x"]);
    e.set_offline(false);
    assert_eq!(
        e.put_programs(
            &t2,
            &a,
            NOW_MS,
            NOW_MS + H,
            &[p("y", "a", NOW_MS, NOW_MS + H)]
        )
        .expect("put"),
        PutOutcome::Stored
    );
}

#[test]
fn g5_day_change_prunes_what_ended_more_than_6_hours_ago() {
    let (e, _) = epg();
    let a = [cid("a")];
    let t = e.begin_refresh(&scope());
    let old = p("old", "a", NOW_MS - 9 * H, NOW_MS - 8 * H);
    let recent = p("recent", "a", NOW_MS - 3 * H, NOW_MS - 2 * H);
    e.put_programs(
        &t,
        &a,
        NOW_MS - 10 * H,
        NOW_MS + H,
        &[old, recent, p("now", "a", NOW_MS - H, NOW_MS + H)],
    )
    .expect("put");
    let all = e.programs(&scope(), &a, NOW_MS - 12 * H, NOW_MS + 2 * H);
    assert_eq!(
        names(&all),
        ["recent", "now"],
        "earlier today stays, ended 6 h ago goes"
    );
    let st = e.slot_state(&scope(), &a, NOW_MS - 10 * H, NOW_MS - 7 * H);
    assert!(st.iter().all(|s| s.fetched.is_none()));
}

#[test]
fn g5_budget_evicts_old_slots_and_keeps_the_window_just_written() {
    let (e, now) = epg();
    let e = e.with_budget(20_000);
    let a = [cid("a")];
    e.put_channels(
        &e.begin_refresh(&scope()),
        &[Channel::new(
            "a",
            "1",
            "A",
            TuneRef::Jellyfin {
                item_id: "a".into(),
            },
        )],
    )
    .expect("channels");
    for i in 0..6i64 {
        *now.lock().expect("clock") = T0 + i as f64;
        let (from, to) = (NOW_MS + i * 4 * H, NOW_MS + (i + 1) * 4 * H);
        let progs: Vec<Program> = (0..8)
            .map(|k| {
                let mut x = p(
                    &format!("p{i}-{k}"),
                    "a",
                    from + k * H / 2,
                    from + (k + 1) * H / 2,
                );
                x.overview = Some("x".repeat(400));
                x
            })
            .collect();
        let t = e.begin_refresh(&scope());
        e.put_programs(&t, &a, from, to, &progs).expect("put");
    }
    assert!(
        e.scope_bytes(&scope()) <= 20_000,
        "{}",
        e.scope_bytes(&scope())
    );
    let last = e.programs(&scope(), &a, NOW_MS + 20 * H, NOW_MS + 24 * H);
    assert_eq!(last.len(), 8, "the window of the last write stays whole");
    assert!(
        e.programs(&scope(), &a, NOW_MS, NOW_MS + 4 * H).is_empty(),
        "the oldest went first"
    );
}

#[test]
fn g5_drop_scope_voids_tickets_and_deletes_the_guide() {
    let (e, _) = epg();
    let a = [cid("a")];
    let other = Scope::new("https://jf.test", "u2");
    let t = e.begin_refresh(&scope());
    let t_other = e.begin_refresh(&other);
    e.put_programs(
        &t,
        &a,
        NOW_MS,
        NOW_MS + H,
        &[p("x", "a", NOW_MS, NOW_MS + H)],
    )
    .expect("put");
    e.put_programs(
        &t_other,
        &a,
        NOW_MS,
        NOW_MS + H,
        &[p("o", "a", NOW_MS, NOW_MS + H)],
    )
    .expect("put");
    let late = e.begin_refresh(&scope());
    e.drop_scope(&scope());
    assert!(e.programs(&scope(), &a, NOW_MS, NOW_MS + H).is_empty());
    assert_eq!(names(&e.programs(&other, &a, NOW_MS, NOW_MS + H)), ["o"]);
    let r = e.put_programs(
        &late,
        &a,
        NOW_MS,
        NOW_MS + H,
        &[p("zombie", "a", NOW_MS, NOW_MS + H)],
    );
    assert_eq!(r, Err(CacheError::StaleTicket));
    assert!(e.programs(&scope(), &a, NOW_MS, NOW_MS + H).is_empty());
}

#[test]
fn g5_channels_and_now_next_read_back() {
    let (e, _) = epg();
    let t = e.begin_refresh(&scope());
    let mk = |id: &str, n: &str| Channel::new(id, n, id, TuneRef::Jellyfin { item_id: id.into() });
    e.put_channels(&t, &[mk("b", "2"), mk("a", "1")])
        .expect("channels");
    let ids: Vec<ChannelId> = e.channels(&scope()).into_iter().map(|c| c.id).collect();
    assert_eq!(ids, [cid("a"), cid("b")]);
    e.put_programs(
        &t,
        &ids,
        NOW_MS - H,
        NOW_MS + 3 * H,
        &[
            p("n", "a", NOW_MS - H, NOW_MS + H),
            p("x", "a", NOW_MS + H, NOW_MS + 2 * H),
        ],
    )
    .expect("put");
    let nn = e.now_next(&scope(), &ids, NOW_MS);
    assert_eq!(nn[0].now.as_ref().map(|p| p.id.0.as_str()), Some("n"));
    assert_eq!(nn[0].next.as_ref().map(|p| p.id.0.as_str()), Some("x"));
    assert!(nn[1].now.is_none() && nn[1].next.is_none());
}

#[test]
fn programs_end_is_the_latest_cached_end() {
    let (epg, _) = epg();
    let t = epg.begin_refresh(&scope());
    assert_eq!(epg.programs_end(&scope()), None);
    let ids = [cid("a")];
    let programs = [
        p("1", "a", NOW_MS, NOW_MS + H),
        p("2", "a", NOW_MS + H, NOW_MS + 3 * H),
    ];
    epg.put_programs(&t, &ids, NOW_MS, NOW_MS + 3 * H, &programs)
        .unwrap();
    assert_eq!(epg.programs_end(&scope()), Some(NOW_MS + 3 * H));
}

#[test]
fn an_empty_server_answer_never_wipes_the_stored_programs() {
    // Servers answer with nothing while they refresh their own guide: no update, rows stay.
    let (e, _) = epg();
    let (a, b) = ([cid("a")], [cid("a"), cid("b")]);
    let t1 = e.begin_refresh(&scope());
    e.put_programs(
        &t1,
        &a,
        NOW_MS,
        NOW_MS + 4 * H,
        &[
            p("in", "a", NOW_MS, NOW_MS + H),
            p("later", "a", NOW_MS + 6 * H, NOW_MS + 7 * H),
        ],
    )
    .expect("put");
    let t2 = e.begin_refresh(&scope());
    let out = e
        .put_programs(&t2, &b, NOW_MS, NOW_MS + 4 * H, &[])
        .expect("put");
    assert_eq!(out, PutOutcome::Stored);
    let got = e.programs(&scope(), &a, NOW_MS, NOW_MS + 8 * H);
    assert_eq!(names(&got), ["in", "later"]);
    // Channel "b" had nothing and still has nothing.
    assert!(
        e.programs(&scope(), &[cid("b")], NOW_MS, NOW_MS + 8 * H)
            .is_empty()
    );
}

#[test]
fn an_answer_that_lacks_one_channel_still_empties_that_channel() {
    // Plex grid: channels without programs are simply not in the answer.
    let (e, _) = epg();
    let b = [cid("a"), cid("b")];
    let t1 = e.begin_refresh(&scope());
    e.put_programs(
        &t1,
        &b,
        NOW_MS,
        NOW_MS + 4 * H,
        &[
            p("a1", "a", NOW_MS, NOW_MS + H),
            p("b1", "b", NOW_MS, NOW_MS + H),
        ],
    )
    .expect("put");
    let t2 = e.begin_refresh(&scope());
    e.put_programs(
        &t2,
        &b,
        NOW_MS,
        NOW_MS + 4 * H,
        &[p("b2", "b", NOW_MS, NOW_MS + H)],
    )
    .expect("put");
    let got = e.programs(&scope(), &b, NOW_MS, NOW_MS + 4 * H);
    assert_eq!(names(&got), ["b2"]);
}
