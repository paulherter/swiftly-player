//! Guide open from a filled in-memory cache: 200 channels x 12 h (CORE-PLAN section 12).
#![allow(clippy::expect_used)]
//! `cargo bench -p swiftly-cache --bench guide_open` (criterion-free: `Instant` loop, median).
use std::time::Instant;

use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_livetv::time::{HALF_HOUR_MS, HOUR_MS};
use swiftly_livetv::{ChannelId, Program};

fn main() {
    let epg = EpgCache::new(
        EntityCache::in_memory(CacheConfig {
            now: std::sync::Arc::new(|| 1_000_000_000.0),
            ..CacheConfig::default()
        })
        .expect("cache"),
    );
    let scope = Scope::new("https://jf.test", "u1");
    let ids: Vec<ChannelId> = (0..200).map(|i| ChannelId(format!("ch{i:04}"))).collect();
    let from = 1_000_000_000_000_i64 - 1_000_000_000_000_i64 % HALF_HOUR_MS;
    let ticket = epg.begin_refresh(&scope);
    for page in ids.chunks(75) {
        let mut progs = Vec::new();
        for (c, id) in page.iter().enumerate() {
            for k in 0..24i64 {
                let s = from + k * HALF_HOUR_MS;
                let mut p =
                    Program::new(&format!("{c}-{k}"), &id.0, s, s + HALF_HOUR_MS, "Programme");
                p.overview = Some("About as long as a server sends it. ".repeat(4));
                progs.push(p);
            }
        }
        epg.put_programs(&ticket, page, from, from + 12 * HOUR_MS, &progs)
            .expect("page");
    }
    let mut ms: Vec<f64> = (0..20)
        .map(|_| {
            let t = Instant::now();
            let rows = epg.programs(&scope, &ids, from, from + 12 * HOUR_MS);
            assert_eq!(rows.len(), 4800);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    println!(
        "programs() 200 ch x 12 h: median {:.1} ms, max {:.1} ms",
        ms[10], ms[19]
    );
}
