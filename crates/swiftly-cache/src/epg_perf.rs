//! Performance budgets of the guide cache (CORE-PLAN section 12). They run only with
//! `SWIFTLY_PERF=1` (timing is meaningless on a loaded machine): `SWIFTLY_PERF=1 cargo test -p
//! swiftly-cache perf_`.
use std::time::Instant;

use swiftly_livetv::geometry::cells;
use swiftly_livetv::time::{FixedOffset, HALF_HOUR_MS, HOUR_MS};
use swiftly_livetv::{Channel, ChannelId, GuideWindow, Program, TuneRef};

use super::*;

const CHANNELS: usize = 200;
const NOW_MS: i64 = 1_000_000_000_000;

/// The cache clock at `NOW_MS`, so the 6-hour pruning keeps the generated guide.
fn clock() -> CacheConfig {
    CacheConfig {
        now: std::sync::Arc::new(|| NOW_MS as f64 / 1000.0),
        ..CacheConfig::default()
    }
}

/// The budgets of section 12 are for the shipping (optimised) build, run as
/// `SWIFTLY_PERF=1 cargo test --release -p swiftly-cache perf_`. An unoptimised build (bundled SQLite
/// at -O0) gets 5x so the test stays usable in the dev profile.
fn scaled(ms: f64) -> f64 {
    if cfg!(debug_assertions) { ms * 5.0 } else { ms }
}

fn enabled() -> bool {
    std::env::var("SWIFTLY_PERF").is_ok_and(|v| v == "1")
}

fn median_ms(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn channel_ids(n: usize) -> Vec<ChannelId> {
    (0..n).map(|i| ChannelId(format!("ch{i:04}"))).collect()
}

/// 24 half-hour programs of about 300 bytes per channel over `[from, from + 12 h)`.
fn programs_for(ids: &[ChannelId], from: i64) -> Vec<Program> {
    let mut out = Vec::new();
    for (c, id) in ids.iter().enumerate() {
        for k in 0..24i64 {
            let s = from + k * HALF_HOUR_MS;
            let mut p = Program::new(
                &format!("{c}-{k}"),
                &id.0,
                s,
                s + HALF_HOUR_MS,
                &format!("Programme {c} number {k}"),
            );
            p.episode_title = Some(format!("Episode title {k}"));
            p.overview = Some(
                "A short description of what is on, about as long as a server sends it. ".repeat(2),
            );
            p.genres = vec!["Drama".to_owned(), "News".to_owned()];
            out.push(p);
        }
    }
    out
}

fn filled() -> (EpgCache, Scope, Vec<ChannelId>, i64) {
    let epg = EpgCache::new(EntityCache::in_memory(clock()).expect("cache"));
    let scope = Scope::new("https://jf.test", "u1");
    let ids = channel_ids(CHANNELS);
    let from = NOW_MS / 1000 * 1000 - NOW_MS % HALF_HOUR_MS;
    let list: Vec<Channel> = ids
        .iter()
        .enumerate()
        .map(|(i, c)| {
            Channel::new(
                &c.0,
                &i.to_string(),
                &c.0,
                TuneRef::Jellyfin {
                    item_id: c.0.clone(),
                },
            )
        })
        .collect();
    let t = epg.begin_refresh(&scope);
    epg.put_channels(&t, &list).expect("channels");
    for page in ids.chunks(75) {
        epg.put_programs(
            &t,
            page,
            from,
            from + 12 * HOUR_MS,
            &programs_for(page, from),
        )
        .expect("page");
    }
    (epg, scope, ids, from)
}

#[test]
fn perf_guide_open_under_100ms() {
    if !enabled() {
        return;
    }
    let (epg, scope, ids, from) = filled();
    let window = GuideWindow::at(from + HOUR_MS, &FixedOffset(60));
    let (mut read, mut geometry, mut total) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..20 {
        let t0 = Instant::now();
        let rows = epg.programs(&scope, &ids, from, from + 12 * HOUR_MS);
        let t1 = Instant::now();
        let mut by: std::collections::HashMap<&ChannelId, Vec<Program>> =
            std::collections::HashMap::new();
        for p in &rows {
            by.entry(&p.channel).or_default().push(p.clone());
        }
        let n: usize = ids
            .iter()
            .map(|c| cells(by.get(c).map_or(&[][..], Vec::as_slice), &window, 5).len())
            .sum();
        let t2 = Instant::now();
        assert_eq!(rows.len(), CHANNELS * 24);
        assert!(n > 0);
        read.push((t1 - t0).as_secs_f64() * 1000.0);
        geometry.push((t2 - t1).as_secs_f64() * 1000.0);
        total.push((t2 - t0).as_secs_f64() * 1000.0);
    }
    let (r, g, t) = (median_ms(read), median_ms(geometry), median_ms(total));
    eprintln!("guide open 200 ch x 12 h: read {r:.1} ms, geometry {g:.1} ms, total {t:.1} ms");
    assert!(r <= scaled(40.0), "read {r} ms > 40 ms");
    assert!(g <= scaled(10.0), "geometry {g} ms > 10 ms");
    assert!(t < scaled(100.0), "total {t} ms >= 100 ms");
}

#[test]
fn perf_put_page_under_30ms() {
    if !enabled() {
        return;
    }
    let epg = EpgCache::new(EntityCache::in_memory(clock()).expect("cache"));
    let scope = Scope::new("https://jf.test", "u1");
    let ids = channel_ids(75);
    let from = NOW_MS - NOW_MS % HALF_HOUR_MS;
    let progs = programs_for(&ids, from);
    let mut times = Vec::new();
    for _ in 0..20 {
        let t = epg.begin_refresh(&scope);
        let t0 = Instant::now();
        epg.put_programs(&t, &ids, from, from + 12 * HOUR_MS, &progs)
            .expect("put");
        times.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    let m = median_ms(times);
    eprintln!("put page 75 ch x 12 h: {m:.1} ms");
    assert!(m < scaled(30.0), "{m} ms >= 30 ms");
}
