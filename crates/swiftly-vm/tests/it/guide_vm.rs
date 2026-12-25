//! The guide view model over a fake provider: paging math, one grid fetch per window, stale
//! answers, the 15-minute refresh, the day change across DST steps and the offline guide.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use common::script::wait_for;
use common::{Gate, Pool, pool};
use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_l10n::Locale;
use swiftly_library::MemoryStore;
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::guide_state::GuideState;
use swiftly_livetv::provider::{Page, SessionIds};
use swiftly_livetv::time::{ZoneOffset, next_day_start_in};
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, FavOrigin, GuideFailure, GuideScope,
    LiveStreamHandle, LiveTvProvider, Program, ProgramId, ServerFamily, TuneFailure, TuneRef,
    TunerInfo, UtcMs,
};
use swiftly_vm::channels_vm::{
    ChannelList, ChannelsInput, ChannelsIntent, ChannelsState, ChannelsVm, Effect, FavouriteMode,
};
use swiftly_vm::guide_vm::{
    Activation, DayLabel, Dir, Focus, GuideBody, GuideIntent, GuideOut, GuideVm, Neighbour,
    PAGE_OVERLAP, PAGE_ROWS, guide_part, pages_for,
};
use swiftly_vm::{Clock, Host, Sleeper};

const H: i64 = 3_600_000;
const MIN: i64 = 60_000;

/// Milliseconds since 1970 for a UTC date and time.
fn utc(y: i64, m: i64, d: i64, h: i64, mi: i64) -> UtcMs {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    ((era * 146_097 + doe - 719_468) * 24 + h) * H + mi * MIN
}

/// Central Europe 2026: +1 h, +2 h from 29 March 01:00 UTC to 25 October 01:00 UTC.
struct Berlin;
impl ZoneOffset for Berlin {
    fn offset_minutes(&self, t: UtcMs) -> i32 {
        if (utc(2026, 3, 29, 1, 0)..utc(2026, 10, 25, 1, 0)).contains(&t) {
            120
        } else {
            60
        }
    }
}

/// A clock the test moves (milliseconds).
struct Clk(Mutex<i64>);
impl Clk {
    fn at(ms: i64) -> Arc<Self> {
        Arc::new(Self(Mutex::new(ms)))
    }
    fn set(&self, ms: i64) {
        *self.0.lock().unwrap() = ms;
    }
    fn ms(&self) -> i64 {
        *self.0.lock().unwrap()
    }
}
impl Clock for Clk {
    fn now(&self) -> f64 {
        self.ms() as f64 / 1000.0
    }
}

/// A sleeper that returns once per `release` and notes how long it was asked to sleep.
#[derive(Default)]
struct Ticker(Arc<Mutex<(u64, u64, Vec<Waker>)>>, Mutex<Vec<f64>>);
impl Ticker {
    fn asked(&self) -> Vec<f64> {
        self.1.lock().unwrap().clone()
    }
    /// How many sleeps have returned so far.
    fn consumed(&self) -> u64 {
        self.0.lock().unwrap().1
    }
    fn release(&self, n: u64) {
        let wakers = {
            let mut s = self.0.lock().unwrap();
            s.0 += n;
            std::mem::take(&mut s.2)
        };
        wakers.into_iter().for_each(Waker::wake);
    }
}
impl Sleeper for Ticker {
    fn sleep(
        &self,
        seconds: f64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        self.1.lock().unwrap().push(seconds);
        let state = Arc::clone(&self.0);
        Box::pin(std::future::poll_fn(move |cx| {
            let mut s = state.lock().unwrap();
            if s.1 < s.0 {
                s.1 += 1;
                Poll::Ready(())
            } else {
                s.2.push(cx.waker().clone());
                Poll::Pending
            }
        }))
    }
}

#[derive(Debug, Clone)]
struct Call {
    ids: Vec<String>,
    from: UtcMs,
    to: UtcMs,
    gen_: u64,
}

struct Fake {
    scope: GuideScope,
    channels: Vec<Channel>,
    clock: Arc<Clk>,
    offline: AtomicBool,
    server_down: AtomicBool,
    hold: AtomicBool,
    /// Every programs call fails with a server error.
    fail_programs: AtomicBool,
    /// The server answers with no programs / no channels at all (it refreshes its own guide).
    empty_programs: AtomicBool,
    empty_channels: AtomicBool,
    /// The channel list waits for `channel_gate` (closed until the test opens it).
    hold_channels: AtomicBool,
    channel_gate: Arc<Gate>,
    channel_calls: AtomicUsize,
    gates: Mutex<HashMap<usize, Arc<Gate>>>,
    calls: Mutex<Vec<Call>>,
    finished: AtomicUsize,
    availability_calls: AtomicUsize,
    /// The availability waits for `availability_gate` (closed until the test opens it).
    hold_availability: AtomicBool,
    availability_gate: Arc<Gate>,
    /// Channels whose programs run two hours instead of one.
    two_hour: Mutex<Vec<String>>,
    /// Channels whose programs carry an episode title and a genre.
    rich: Mutex<Vec<String>>,
    /// Every network answer takes this long (milliseconds); 0 answers at once.
    delay_ms: AtomicU64,
    /// Programs of five minutes instead of one hour: a big write into the cache.
    dense: AtomicBool,
}

/// Resolves after `ms` without holding a worker (a timer thread wakes the task).
async fn delay(ms: u64) {
    if ms == 0 {
        return;
    }
    let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    let started = AtomicBool::new(false);
    std::future::poll_fn(move |cx| {
        if std::time::Instant::now() >= until {
            return Poll::Ready(());
        }
        if !started.swap(true, Ordering::SeqCst) {
            let waker = cx.waker().clone();
            std::thread::spawn(move || {
                std::thread::sleep(until - std::time::Instant::now().min(until));
                waker.wake();
            });
        }
        Poll::Pending
    })
    .await;
}

impl Fake {
    fn new(scope: GuideScope, n: u32, clock: &Arc<Clk>) -> Arc<Self> {
        let channels = (0..n)
            .map(|i| {
                Channel::new(
                    &format!("c{i:03}"),
                    &(i + 1).to_string(),
                    &format!("Channel {i}"),
                    TuneRef::Jellyfin {
                        item_id: format!("c{i:03}"),
                    },
                )
            })
            .collect();
        Arc::new(Self {
            scope,
            channels,
            clock: Arc::clone(clock),
            offline: AtomicBool::new(false),
            server_down: AtomicBool::new(false),
            hold: AtomicBool::new(false),
            fail_programs: AtomicBool::new(false),
            empty_programs: AtomicBool::new(false),
            empty_channels: AtomicBool::new(false),
            hold_channels: AtomicBool::new(false),
            channel_gate: Arc::new(Gate::default()),
            channel_calls: AtomicUsize::new(0),
            gates: Mutex::new(HashMap::new()),
            calls: Mutex::new(Vec::new()),
            finished: AtomicUsize::new(0),
            availability_calls: AtomicUsize::new(0),
            hold_availability: AtomicBool::new(false),
            availability_gate: Arc::new(Gate::default()),
            two_hour: Mutex::new(Vec::new()),
            rich: Mutex::new(Vec::new()),
            delay_ms: AtomicU64::new(0),
            dense: AtomicBool::new(false),
        })
    }
    fn gate(&self, i: usize) -> Arc<Gate> {
        Arc::clone(self.gates.lock().unwrap().entry(i).or_default())
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
    fn set_offline(&self, on: bool) {
        self.offline.store(on, Ordering::SeqCst);
    }
    fn set_server_down(&self, on: bool) {
        self.server_down.store(on, Ordering::SeqCst);
    }
}

impl LiveTvProvider for Fake {
    fn family(&self) -> ServerFamily {
        ServerFamily::Jellyfin
    }
    fn guide_scope(&self) -> GuideScope {
        self.scope
    }
    async fn availability(&self) -> Result<Availability, GuideFailure> {
        self.availability_calls.fetch_add(1, Ordering::SeqCst);
        if self.hold_availability.load(Ordering::SeqCst) {
            self.availability_gate.wait().await;
        }
        delay(self.delay_ms.load(Ordering::SeqCst)).await;
        if self.offline.load(Ordering::SeqCst) {
            return Err(GuideFailure::Offline);
        }
        if self.server_down.load(Ordering::SeqCst) {
            return Err(GuideFailure::Server);
        }
        let now = self.clock.ms();
        Ok(Availability {
            enabled: true,
            tuner: TunerInfo {
                count: Some(2),
                busy_known: false,
            },
            guide_days: (now, now + 3 * 24 * H),
        })
    }
    async fn channels(&self, page: Page) -> Result<ChannelPage, GuideFailure> {
        self.channel_calls.fetch_add(1, Ordering::SeqCst);
        if self.hold_channels.load(Ordering::SeqCst) {
            self.channel_gate.wait().await;
        }
        if self.offline.load(Ordering::SeqCst) {
            return Err(GuideFailure::Offline);
        }
        if self.server_down.load(Ordering::SeqCst) {
            return Err(GuideFailure::Server);
        }
        if self.empty_channels.load(Ordering::SeqCst) {
            return Ok(ChannelPage {
                channels: Vec::new(),
                start: 0,
                total: Some(0),
            });
        }
        let all = &self.channels;
        let total = u32::try_from(all.len()).unwrap();
        // Plex pages its one list locally, like `LiveSource`.
        let start = (page.start as usize).min(all.len());
        let end = (start + page.limit as usize).min(all.len());
        Ok(ChannelPage {
            channels: all[start..end].to_vec(),
            start: u32::try_from(start).unwrap(),
            total: Some(total),
        })
    }
    async fn programs(
        &self,
        channels: &[ChannelId],
        from: UtcMs,
        to: UtcMs,
        generation: u64,
    ) -> Result<Vec<Program>, GuideFailure> {
        let idx = {
            let mut calls = self.calls.lock().unwrap();
            calls.push(Call {
                ids: channels.iter().map(|c| c.0.clone()).collect(),
                from,
                to,
                gen_: generation,
            });
            calls.len() - 1
        };
        if self.hold.load(Ordering::SeqCst) {
            self.gate(idx).wait().await;
        }
        delay(self.delay_ms.load(Ordering::SeqCst)).await;
        self.finished.fetch_add(1, Ordering::SeqCst);
        if self.offline.load(Ordering::SeqCst) {
            return Err(GuideFailure::Offline);
        }
        if self.fail_programs.load(Ordering::SeqCst) {
            return Err(GuideFailure::Server);
        }
        if self.empty_programs.load(Ordering::SeqCst) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for c in channels {
            let mut t = from;
            let step = if self.dense.load(Ordering::SeqCst) {
                5 * MIN
            } else if self.two_hour.lock().unwrap().contains(&c.0) {
                2 * H
            } else {
                H
            };
            while t < to {
                let e = (t + step).min(to);
                let mut p = Program::new(
                    &format!("{}-{generation}-{t}", c.0),
                    &c.0,
                    t,
                    e,
                    &format!("g{generation}"),
                );
                if self.rich.lock().unwrap().contains(&c.0) {
                    p.episode_title = Some("Pilot".into());
                    p.genres = vec!["Drama".into(), "Crime".into()];
                    p.overview = Some("A detective returns home.".into());
                }
                out.push(p);
                t = e;
            }
        }
        Ok(out)
    }
    async fn program_detail(&self, _id: &ProgramId) -> Result<Program, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn on_now(&self, _limit: u32) -> Result<Vec<Program>, GuideFailure> {
        Ok(Vec::new())
    }
    async fn set_favourite(&self, _c: &ChannelId, _on: bool) -> Result<FavOrigin, GuideFailure> {
        Ok(FavOrigin::Local)
    }
    async fn open(
        &self,
        _t: &TuneRef,
        _g: u64,
        _s: &SessionIds,
    ) -> Result<LiveStreamHandle, TuneFailure> {
        Err(TuneFailure::Offline)
    }
    async fn close(&self, _c: &CloseRef, _via: swiftly_livetv::CloseVia) {}
}

struct Rig {
    vm: GuideVm<Fake>,
    fake: Arc<Fake>,
    clock: Arc<Clk>,
    ticker: Arc<Ticker>,
    cache: EpgCache,
}

fn scope() -> Scope {
    Scope::new("https://tv.example.test", "u1")
}

fn new_cache(clock: &Arc<Clk>) -> EpgCache {
    let c = Arc::clone(clock);
    let config = CacheConfig {
        now: Arc::new(move || c.ms() as f64 / 1000.0),
        ..CacheConfig::default()
    };
    EpgCache::new(EntityCache::in_memory(config).expect("cache"))
}

fn rig_on(
    clock: &Arc<Clk>,
    cache: EpgCache,
    scope_kind: GuideScope,
    n: u32,
    zone: Arc<dyn ZoneOffset + Send + Sync>,
) -> Rig {
    let fake = Fake::new(scope_kind, n, clock);
    let ticker = Arc::new(Ticker::default());
    let host = Host {
        spawner: Arc::new(Pool(pool())),
        clock: Arc::clone(clock) as Arc<dyn Clock>,
        store: Arc::new(MemoryStore::new()),
        locale: Locale::parse("de"),
        device_name: "Test".into(),
        client_version: "0.0.0".into(),
        cache: None,
        zone,
    };
    let vm = GuideVm::new(
        Arc::clone(&fake),
        host,
        cache.clone(),
        scope(),
        Arc::clone(&ticker) as Arc<dyn Sleeper>,
    );
    Rig {
        vm,
        fake,
        clock: Arc::clone(clock),
        ticker,
        cache,
    }
}

/// 10 June 2026 12:05 UTC, Berlin: the window runs 12:00 to 24:00 UTC.
fn rig(scope_kind: GuideScope, n: u32) -> Rig {
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    rig_on(&clock, cache, scope_kind, n, Arc::new(Berlin))
}

fn live(r: &Rig) -> bool {
    matches!(r.vm.state().state, GuideState::Live { .. })
}

fn ids(from: u32, to: u32) -> Vec<String> {
    (from..to).map(|i| format!("c{i:03}")).collect()
}

// ---- paging math ----------------------------------------------------------------------------

#[test]
fn paging_constants_follow_the_plan() {
    assert_eq!((PAGE_ROWS, PAGE_OVERLAP), (75, 37));
}

#[test]
fn per_channel_paging_math_at_the_edges() {
    let total = 160; // pages 0 (0..75), 1 (75..150), 2 (150..160)
    let cases: &[(u32, u32, &[u32])] = &[
        (0, 10, &[0]),
        (0, 1, &[0]),
        (36, 1, &[0]),    // rows 0..74
        (37, 1, &[0]),    // rows 0..75: the overlap just reaches page 0's last row
        (38, 1, &[0, 1]), // rows 1..76
        (74, 1, &[0, 1]), // the last row of page 0 pulls page 1
        (75, 1, &[0, 1]), // the first row of page 1 keeps page 0
        (112, 1, &[1]),   // rows 75..150
        (113, 1, &[1, 2]),
        (159, 1, &[1, 2]),  // the last row
        (500, 10, &[1, 2]), // beyond the end: clamped to the last row
        (0, 0, &[0]),       // an empty range still holds its first row
    ];
    for &(first, count, expect) in cases {
        assert_eq!(
            pages_for(first, count, total),
            expect,
            "first {first}, count {count}"
        );
    }
    assert_eq!(
        pages_for(0, 10, 0),
        Vec::<u32>::new(),
        "no channels, no pages"
    );
    assert_eq!(pages_for(0, 1, 1), [0]);
    assert_eq!(pages_for(74, 1, 75), [0], "one full page only");
    assert_eq!(pages_for(74, 1, 76), [0, 1], "a 76th channel opens page 1");
}

#[test]
fn the_vm_fetches_one_page_of_75_per_call_and_only_what_is_missing() {
    let r = rig(GuideScope::PerChannel, 160);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let w = r.vm.window().window;
    let calls = r.fake.calls();
    assert_eq!(calls.len(), 1, "page 0 only");
    assert_eq!(calls[0].ids, ids(0, 75));
    assert_eq!((calls[0].from, calls[0].to), (w.origin, w.end));
    assert!(
        r.vm.rows(0, 3)
            .iter()
            .all(|row| row.loaded && !row.cells.is_empty())
    );
    assert!(!r.vm.rows(100, 1)[0].loaded, "page 1 is still a skeleton");

    r.vm.send(GuideIntent::ScrollTo {
        first_row: 74,
        count: 1,
    });
    wait_for("page 1", || r.fake.calls().len() == 2);
    assert_eq!(r.fake.calls()[1].ids, ids(75, 150));

    // Page 0 and 1 are loaded: this asks for nothing; the next call proves it.
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 75,
        count: 1,
    });
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 159,
        count: 1,
    });
    wait_for("page 2", || r.fake.calls().len() == 3);
    assert_eq!(r.fake.calls()[2].ids, ids(150, 160));
    wait_for("rows", || r.vm.rows(155, 1)[0].loaded);
    assert_eq!(r.fake.calls().len(), 3);
}

#[test]
fn a_page_that_is_already_in_flight_is_not_asked_twice() {
    let r = rig(GuideScope::PerChannel, 160);
    r.fake.hold.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Open);
    wait_for("first call", || r.fake.calls().len() == 1);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 5,
    });
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 10,
        count: 5,
    });
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 80,
        count: 5,
    });
    // The shell scrolled while the first answer was on its way: nothing new is asked yet.
    // Sync point: the scrolls are applied (a row read takes the same lock they ran under).
    let _ = r.vm.rows(0, 1);
    for _ in 0..50 {
        std::thread::yield_now();
    }
    assert_eq!(
        r.fake.calls().len(),
        1,
        "page 0 is in flight: not asked twice"
    );
    // That range is picked up once the refresh has answered, and page 0 is not asked again.
    r.fake.gate(0).open();
    wait_for("second call", || r.fake.calls().len() == 2);
    assert_eq!(r.fake.calls()[1].ids, ids(75, 150));
    r.fake.hold.store(false, Ordering::SeqCst);
    r.fake.gate(1).open();
    wait_for("rows", || {
        r.vm.rows(100, 1)[0].loaded && r.vm.rows(0, 1)[0].loaded
    });
    assert_eq!(r.fake.calls().len(), 2);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(
        std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(256)
    ))]
    #[test]
    fn pages_cover_exactly_the_rows_of_the_range_plus_overlap(
        total in 0u32..2000, first in 0u32..2500, count in 0u32..200
    ) {
        let pages = pages_for(first, count, total);
        if total == 0 {
            proptest::prop_assert!(pages.is_empty());
            return Ok(());
        }
        let first_c = first.min(total - 1);
        let lo = first_c.saturating_sub(PAGE_OVERLAP);
        let hi = (first_c + count.max(1) + PAGE_OVERLAP).min(total);
        let expect: Vec<u32> = (lo / PAGE_ROWS..=(hi - 1) / PAGE_ROWS).collect();
        proptest::prop_assert_eq!(&pages, &expect);
        proptest::prop_assert!(pages.windows(2).all(|w| w[0] < w[1]));
        proptest::prop_assert!(pages.iter().all(|p| *p < total.div_ceil(PAGE_ROWS)));
        // The row range itself is always inside the pages.
        let own = first_c / PAGE_ROWS;
        proptest::prop_assert!(pages.contains(&own));
    }
}

// ---- Global: one grid fetch per window -----------------------------------------------------------

#[test]
fn global_scope_makes_exactly_one_fetch_per_window() {
    let r = rig(GuideScope::Global, 200);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    assert_eq!(r.fake.calls().len(), 1);
    assert_eq!(
        r.fake.calls()[0].ids,
        ids(0, 200),
        "the whole lineup in one call"
    );
    assert!(r.vm.rows(190, 1)[0].loaded, "every page is marked loaded");

    for (first, count) in [(80, 10), (150, 10), (199, 1), (0, 5)] {
        r.vm.send(GuideIntent::ScrollTo {
            first_row: first,
            count,
        });
    }
    let tomorrow = utc(2026, 6, 10, 22, 0);
    r.vm.send(GuideIntent::Day(tomorrow));
    wait_for("the next window", || {
        r.fake.calls().len() >= 2 && r.vm.rows(190, 1)[0].loaded
    });
    let calls = r.fake.calls();
    assert_eq!(calls.len(), 2, "one more fetch, for the new window only");
    assert_eq!(calls[1].ids, ids(0, 200));
    assert_eq!(calls[1].from, r.vm.window().window.origin);
    assert_eq!(calls[1].from, tomorrow);
}

// ---- generations ----------------------------------------------------------------------------

#[test]
fn an_answer_of_an_older_generation_is_dropped() {
    let r = rig(GuideScope::PerChannel, 10);
    r.fake.hold.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Open);
    wait_for("first fetch", || r.fake.calls().len() == 1);
    assert_eq!(r.vm.state().state, GuideState::Loading);

    // The user moves to another day while the first window is still on its way.
    r.vm.send(GuideIntent::Day(utc(2026, 6, 10, 22, 0)));
    wait_for("second fetch", || r.fake.calls().len() == 2);
    let calls = r.fake.calls();
    assert!(
        calls[1].gen_ > calls[0].gen_,
        "a new window is a new generation"
    );

    // The old answer comes back first, at the old time: it must change nothing.
    r.fake.gate(0).open();
    wait_for("old answer returned", || {
        r.fake.finished.load(Ordering::SeqCst) == 1
    });
    r.clock.set(utc(2026, 6, 10, 12, 6));
    r.fake.gate(1).open();
    wait_for("live", || live(&r));
    assert_eq!(
        r.vm.state().state,
        GuideState::Live {
            fetched: utc(2026, 6, 10, 12, 6)
        },
        "the state comes from the current generation's answer"
    );
    let rows = r.vm.rows(0, 10);
    assert!(rows.iter().all(|row| row.loaded));
    let want = format!("g{}", calls[1].gen_);
    assert!(
        rows.iter()
            .flat_map(|row| &row.cells)
            .filter(|c| !c.title.is_empty())
            .all(|c| c.title == want),
        "no program of the old generation is shown"
    );
}

#[test]
fn parts_report_what_changed() {
    let r = rig(GuideScope::PerChannel, 10);
    let seen = r.vm.version();
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let change = futures_executor::block_on(r.vm.changed(seen));
    let all = guide_part::WINDOW | guide_part::ROWS | guide_part::STATE | guide_part::DAYS;
    assert_eq!(change.parts & all, all);
    let seen = r.vm.version();
    r.vm.send(GuideIntent::SetMinCellMinutes(30));
    let change = futures_executor::block_on(r.vm.changed(seen));
    assert_eq!(change.parts, guide_part::ROWS | guide_part::WINDOW);
    assert_eq!(r.vm.window().min_cell_minutes, 30);
}

// ---- the 15-minute refresh ---------------------------------------------------------------------

#[test]
fn the_guide_refreshes_after_15_minutes_and_not_before() {
    let r = rig(GuideScope::PerChannel, 10);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let t0 = r.clock.ms();
    assert_eq!(r.vm.state().state, GuideState::Live { fetched: t0 });
    r.vm.send(GuideIntent::Visible(true));

    // 14 minutes: the now line moves, nothing is fetched.
    r.clock.set(t0 + 14 * MIN);
    r.ticker.release(1);
    wait_for("tick", || r.vm.window().window.now == t0 + 14 * MIN);
    assert_eq!(r.vm.state().state, GuideState::Live { fetched: t0 });
    assert_eq!(r.fake.calls().len(), 1);
    assert_eq!(r.vm.now_line_min(), 14 + 5);

    // 16 minutes: the guide is cached and refreshing, then live again.
    r.fake.hold.store(true, Ordering::SeqCst);
    r.clock.set(t0 + 16 * MIN);
    r.ticker.release(1);
    wait_for("refresh", || r.fake.calls().len() == 2);
    assert_eq!(
        r.vm.state().state,
        GuideState::Cached {
            refreshing: true,
            fetched: t0
        }
    );
    let calls = r.fake.calls();
    assert!(calls[1].gen_ > calls[0].gen_);
    r.fake.gate(1).open();
    wait_for("live again", || live(&r));
    assert_eq!(
        r.vm.state().state,
        GuideState::Live {
            fetched: t0 + 16 * MIN
        }
    );
    // A tick right after does nothing more.
    r.clock.set(t0 + 17 * MIN);
    r.ticker.release(1);
    wait_for("tick", || r.vm.window().window.now == t0 + 17 * MIN);
    assert_eq!(r.fake.calls().len(), 2);
}

#[test]
fn ticks_stop_when_the_guide_is_hidden() {
    let r = rig(GuideScope::PerChannel, 3);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let t0 = r.clock.ms();
    r.vm.send(GuideIntent::Visible(true));
    r.vm.send(GuideIntent::Visible(false));
    r.clock.set(t0 + 20 * MIN);
    r.ticker.release(1);
    // Sync point: the released tick has been consumed by the loop (it has gone back to sleep)
    // before we look, so a missing guard would already have moved the window.
    wait_for("tick consumed", || r.ticker.consumed() == 1);
    for _ in 0..50 {
        std::thread::yield_now();
    }
    assert_eq!(r.vm.window().window.now, t0, "hidden: the now line stands");
    assert_eq!(r.fake.calls().len(), 1, "hidden: no refresh");
    // Showing it again catches up at once (the app came back to the front).
    r.vm.send(GuideIntent::Visible(true));
    wait_for("catch-up", || r.vm.window().window.now == t0 + 20 * MIN);
    wait_for("refresh", || r.fake.calls().len() == 2);
}

/// Los Angeles in winter, a zone west of UTC.
struct Pacific;
impl ZoneOffset for Pacific {
    fn offset_minutes(&self, _t: UtcMs) -> i32 {
        -480
    }
}

/// The labels of the ruler as the shells read them.
fn ruler_labels(r: &Rig) -> Vec<String> {
    r.vm.ruler().iter().map(|t| t.label()).collect()
}

#[test]
fn the_ruler_has_ready_labels_in_the_host_zone() {
    // 12:05 UTC: 14:05 in Berlin (summer), 04:05 in Los Angeles. `later` is the first label 10 h on:
    // Berlin has passed local midnight (the window rebased to the new day), Los Angeles has not.
    for (zone, first, later) in [
        (
            Arc::new(Berlin) as Arc<dyn ZoneOffset + Send + Sync>,
            "14:00",
            "00:00",
        ),
        (Arc::new(Pacific), "04:00", "04:00"),
    ] {
        let clock = Clk::at(utc(2026, 6, 10, 12, 5));
        let r = rig_on(&clock, new_cache(&clock), GuideScope::PerChannel, 3, zone);
        // Before the guide opens the ruler already counts the host zone.
        assert_eq!(ruler_labels(&r).first().map(String::as_str), Some(first));
        r.vm.send(GuideIntent::Open);
        wait_for("live", || live(&r));
        let labels = ruler_labels(&r);
        assert_eq!(labels.first().map(String::as_str), Some(first));
        assert!(labels.len() >= 24, "12 h of half hours at least");
        assert!(labels[1].ends_with(":30"));
        // The ticks sit on the grid's minutes.
        assert!(
            r.vm.ruler()
                .iter()
                .enumerate()
                .all(|(i, t)| t.minute == i as u32 * 30),
            "ticks every 30 minutes from the origin"
        );
        // After a tick 10 h on the ruler follows the window.
        r.vm.send(GuideIntent::Visible(true));
        r.clock.set(r.clock.ms() + 10 * H);
        r.ticker.release(1);
        wait_for("tick", || r.vm.window().window.now == r.clock.ms());
        assert_eq!(ruler_labels(&r).first().map(String::as_str), Some(later));
    }
}

#[test]
fn the_now_tag_is_the_local_clock_and_follows_the_tick() {
    // 12:05 UTC: 14:05 Berlin (summer), 04:05 Los Angeles; the text never depends on the locale.
    for (zone, first, later) in [
        (
            Arc::new(Berlin) as Arc<dyn ZoneOffset + Send + Sync>,
            "14:05",
            "00:15",
        ),
        (Arc::new(Pacific), "04:05", "14:15"),
    ] {
        let clock = Clk::at(utc(2026, 6, 10, 12, 5));
        let r = rig_on(&clock, new_cache(&clock), GuideScope::PerChannel, 3, zone);
        assert_eq!(r.vm.now_label(), first);
        r.vm.send(GuideIntent::Open);
        wait_for("live", || live(&r));
        r.vm.send(GuideIntent::Visible(true));
        r.clock.set(r.clock.ms() + 10 * H + 10 * MIN);
        r.ticker.release(1);
        wait_for("tick", || r.vm.window().window.now == r.clock.ms());
        assert_eq!(r.vm.now_label(), later);
    }
}

/// The live clock wakes with the wall clock's minute, not a minute after the guide was opened: opened at
/// 12:05:42 it stood at 14:05 until 14:06:42.
#[test]
fn the_tick_comes_with_the_full_minute() {
    let clock = Clk::at(utc(2026, 6, 10, 12, 5) + 42_000);
    let r = rig_on(
        &clock,
        new_cache(&clock),
        GuideScope::PerChannel,
        3,
        Arc::new(Berlin),
    );
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    r.vm.send(GuideIntent::Visible(true));
    wait_for("first sleep", || r.ticker.asked().len() == 1);
    let first = r.ticker.asked()[0];
    assert!((18.0..18.1).contains(&first), "to 12:06:00, not {first} s");
    r.clock.set(utc(2026, 6, 10, 12, 6) + 20);
    r.ticker.release(1);
    wait_for("second sleep", || r.ticker.asked().len() == 2);
    assert_eq!(r.vm.now_label(), "14:06");
    let second = r.ticker.asked()[1];
    assert!(
        (59.9..60.1).contains(&second),
        "a whole minute, not {second} s"
    );
}

// ---- days and DST ----------------------------------------------------------------------------------

/// `(local midnight to open, expected minutes of that day)` around the two DST steps.
#[test]
fn a_day_across_a_dst_step_has_its_real_length() {
    // Spring: 29 March 2026 has 23 hours; autumn: 25 October 2026 has 25.
    for (now, day, minutes) in [
        (utc(2026, 3, 28, 22, 30), utc(2026, 3, 28, 23, 0), 23 * 60),
        (utc(2026, 3, 28, 22, 30), utc(2026, 3, 29, 22, 0), 24 * 60),
        (utc(2026, 10, 24, 22, 30), utc(2026, 10, 24, 22, 0), 25 * 60),
        (utc(2026, 10, 24, 22, 30), utc(2026, 10, 25, 23, 0), 24 * 60),
    ] {
        let clock = Clk::at(now);
        let r = rig_on(
            &clock,
            new_cache(&clock),
            GuideScope::PerChannel,
            3,
            Arc::new(Berlin),
        );
        r.vm.send(GuideIntent::Open);
        wait_for("live", || live(&r));
        let before = r.fake.calls().len();
        r.vm.send(GuideIntent::Day(day + 17 * MIN)); // any instant of the day picks the day
        wait_for("fetch", || r.fake.calls().len() > before);
        let w = r.vm.window().window;
        assert_eq!(w.origin, day, "the day starts at local midnight");
        assert_eq!((w.end - w.origin) / MIN, minutes, "now {now}, day {day}");
        let call = r.fake.calls().pop().unwrap();
        assert_eq!((call.from, call.to), (w.origin, w.end));
        assert_eq!(w.end, next_day_start_in(&Berlin, day));
    }
}

#[test]
fn the_window_rebases_at_local_midnight_on_the_dst_day() {
    // 23:59:30 local on 28 March (22:59:30 UTC); one tick later it is the 23-hour day.
    let clock = Clk::at(utc(2026, 3, 28, 22, 59) + 30_000);
    let r = rig_on(
        &clock,
        new_cache(&clock),
        GuideScope::PerChannel,
        3,
        Arc::new(Berlin),
    );
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let old = r.vm.window().window;
    r.vm.send(GuideIntent::Visible(true));
    clock.set(utc(2026, 3, 28, 23, 0) + 30_000);
    r.ticker.release(1);
    wait_for("rebase", || r.vm.window().window.origin != old.origin);
    let w = r.vm.window().window;
    assert_eq!(w.origin, utc(2026, 3, 28, 23, 0));
    assert_eq!(w.day_start_local, w.origin);
    assert_eq!((w.end - w.origin) / MIN, 23 * 60);
    wait_for("fetch for the new window", || r.fake.calls().len() == 2);
    let call = r.fake.calls().pop().unwrap();
    assert_eq!((call.from, call.to), (w.origin, w.end));
    wait_for("live", || live(&r));
}

#[test]
fn the_day_picker_lists_local_days_up_to_the_end_of_the_guide() {
    let clock = Clk::at(utc(2026, 3, 28, 22, 30));
    let r = rig_on(
        &clock,
        new_cache(&clock),
        GuideScope::PerChannel,
        3,
        Arc::new(Berlin),
    );
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let days = r.vm.days();
    assert!(days.len() >= 4, "{days:?}");
    assert!(days[0].is_today && days[0].label == DayLabel::Today);
    assert_eq!(days[1].label, DayLabel::Tomorrow);
    assert!(days[1..].iter().all(|d| !d.is_today));
    assert_eq!(days[0].day_start_utc_ms, utc(2026, 3, 27, 23, 0));
    assert_eq!(days[1].day_start_utc_ms, utc(2026, 3, 28, 23, 0));
    assert_eq!(
        days[2].day_start_utc_ms,
        utc(2026, 3, 29, 22, 0),
        "the 23-hour day"
    );
    assert!(matches!(days[2].label, DayLabel::Weekday(_)));
    let guide_end = clock.ms() + 3 * 24 * H;
    assert!(days.iter().all(|d| d.day_start_utc_ms <= guide_end));
}

#[test]
fn jump_to_now_returns_to_the_rolling_window() {
    let r = rig(GuideScope::PerChannel, 3);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let first = r.vm.window().window;
    r.vm.send(GuideIntent::Day(utc(2026, 6, 11, 22, 0)));
    wait_for("day", || {
        r.vm.window().window.origin == utc(2026, 6, 11, 22, 0)
    });
    assert!(!r.vm.window().window.contains_now());
    r.vm.send(GuideIntent::JumpToNow);
    wait_for("back", || r.vm.window().window == first);
    assert_eq!(r.vm.now_line_min(), 5);
}

// ---- offline ------------------------------------------------------------------------------------

#[test]
fn offline_the_guide_is_served_from_the_cache() {
    // A first session fetches and stores the guide.
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    let a = rig_on(
        &clock,
        cache.clone(),
        GuideScope::PerChannel,
        5,
        Arc::new(Berlin),
    );
    a.vm.send(GuideIntent::Open);
    wait_for("live", || live(&a));
    let t0 = clock.ms();
    let online: Vec<_> = a.vm.rows(0, 5);
    assert!(online.iter().all(|r| r.loaded));

    // 20 minutes later the app starts without a network.
    clock.set(t0 + 20 * MIN);
    let b = rig_on(
        &clock,
        cache.clone(),
        GuideScope::PerChannel,
        5,
        Arc::new(Berlin),
    );
    b.fake.set_offline(true);
    b.vm.send(GuideIntent::Open);
    wait_for("offline", || {
        matches!(b.vm.state().state, GuideState::Offline { .. })
    });
    assert_eq!(
        b.vm.state().state,
        GuideState::Offline {
            has_cache: true,
            fetched: t0
        },
        "the cache stays readable"
    );
    assert!(cache.is_offline(), "writes are skipped while offline");
    let rows = b.vm.rows(0, 5);
    assert_eq!(rows.len(), 5);
    assert!(
        rows.iter().all(|r| r.loaded && !r.cells.is_empty()),
        "{rows:?}"
    );
    assert_eq!(
        rows[0].cells.first().map(|c| c.title.clone()),
        online[0].cells.first().map(|c| c.title.clone())
    );
    assert_eq!(b.vm.window().channels, 5);

    // The connection comes back: one refresh, then live.
    b.fake.set_offline(false);
    b.vm.send(GuideIntent::Refresh);
    wait_for("live", || live(&b));
    assert!(!cache.is_offline());
    assert_eq!(
        b.vm.state().state,
        GuideState::Live {
            fetched: t0 + 20 * MIN
        }
    );
}

#[test]
fn a_failed_first_load_with_a_cache_is_stale_with_the_cache_time() {
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    let a = rig_on(
        &clock,
        cache.clone(),
        GuideScope::PerChannel,
        5,
        Arc::new(Berlin),
    );
    a.vm.send(GuideIntent::Open);
    wait_for("live", || live(&a));
    let t0 = clock.ms();

    // 20 minutes later the app starts and the server answers with an error.
    clock.set(t0 + 20 * MIN);
    let b = rig_on(&clock, cache, GuideScope::PerChannel, 5, Arc::new(Berlin));
    b.fake.set_server_down(true);
    b.vm.send(GuideIntent::Open);
    wait_for("stale", || {
        matches!(b.vm.state().state, GuideState::Stale { .. })
    });
    assert_eq!(
        b.vm.state().state,
        GuideState::Stale {
            fetched: t0,
            failure: GuideFailure::Server
        },
        "the cache time stays, so the guide can say when it was updated"
    );
    assert!(b.vm.rows(0, 5).iter().all(|r| r.loaded));
}

#[test]
fn a_fresh_cache_opens_without_a_request() {
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    let a = rig_on(
        &clock,
        cache.clone(),
        GuideScope::PerChannel,
        5,
        Arc::new(Berlin),
    );
    a.vm.send(GuideIntent::Open);
    wait_for("live", || live(&a));
    let t0 = clock.ms();
    clock.set(t0 + 5 * MIN);
    let b = rig_on(&clock, cache, GuideScope::PerChannel, 5, Arc::new(Berlin));
    b.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 5,
    });
    b.vm.send(GuideIntent::Open);
    assert_eq!(
        b.vm.state().state,
        GuideState::Cached {
            refreshing: false,
            fetched: t0
        }
    );
    assert!(b.vm.rows(0, 5).iter().all(|r| r.loaded));
    assert_eq!(b.fake.availability_calls.load(Ordering::SeqCst), 0);
    assert!(b.fake.calls().is_empty());
}

#[test]
fn offline_without_a_cache_has_nothing_to_show() {
    let r = rig(GuideScope::PerChannel, 5);
    r.fake.set_offline(true);
    r.vm.send(GuideIntent::Open);
    wait_for("offline", || {
        matches!(r.vm.state().state, GuideState::Offline { .. })
    });
    assert_eq!(
        r.vm.state().state,
        GuideState::Offline {
            has_cache: false,
            fetched: 0
        }
    );
    assert!(r.vm.rows(0, 5).is_empty());
    assert!(r.cache.channels(&scope()).is_empty());
}

// ---- days from the cache --------------------------------------------------------------------

#[test]
fn the_day_picker_opens_with_the_days_the_cache_holds_even_offline() {
    // A cache that holds programs until tomorrow noon (Berlin), no network and no earlier
    // answer of the server in this session.
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    let seed = cache.begin_refresh(&scope());
    let list: Vec<Channel> = (0..3)
        .map(|i| {
            Channel::new(
                &format!("c{i:03}"),
                &(i + 1).to_string(),
                &format!("Channel {i}"),
                TuneRef::Jellyfin {
                    item_id: format!("c{i:03}"),
                },
            )
        })
        .collect();
    cache.put_channels(&seed, &list).unwrap();
    let id = ChannelId("c000".into());
    let from = utc(2026, 6, 10, 12, 0);
    let to = utc(2026, 6, 11, 10, 0);
    let programs = vec![Program::new("p", "c000", from, to, "Long")];
    cache
        .put_programs(&seed, std::slice::from_ref(&id), from, to, &programs)
        .unwrap();
    let r = rig_on(&clock, cache, GuideScope::PerChannel, 3, Arc::new(Berlin));
    r.fake.set_offline(true);
    r.vm.send(GuideIntent::Open);
    let days = r.vm.days();
    assert_eq!(
        days.iter().map(|d| d.label).collect::<Vec<_>>(),
        [DayLabel::Today, DayLabel::Tomorrow],
        "{days:?}"
    );
    assert_eq!(days[1].day_start_utc_ms, utc(2026, 6, 10, 22, 0));
}

#[test]
fn the_day_picker_moves_on_at_local_midnight_while_another_day_is_shown() {
    // 23:50 on 10 June in Berlin; the user looks at tomorrow, so the window never rebases, and
    // the guide is not 15 minutes old when midnight passes, so no refresh recomputes the days.
    let clock = Clk::at(utc(2026, 6, 10, 21, 50));
    let r = rig_on(
        &clock,
        new_cache(&clock),
        GuideScope::PerChannel,
        3,
        Arc::new(Berlin),
    );
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let tomorrow = utc(2026, 6, 10, 22, 0);
    r.vm.send(GuideIntent::Day(tomorrow));
    wait_for("day", || r.vm.window().window.origin == tomorrow);
    r.vm.send(GuideIntent::Visible(true));
    assert_eq!(r.vm.days()[0].day_start_utc_ms, utc(2026, 6, 9, 22, 0));
    wait_for("settled", || live(&r));

    // 00:00:30 on 11 June in Berlin.
    r.clock.set(tomorrow + 30_000);
    r.ticker.release(1);
    wait_for("tick", || r.vm.window().window.now == tomorrow + 30_000);
    let days = r.vm.days();
    assert_eq!(days[0].day_start_utc_ms, tomorrow, "{days:?}");
    assert!(days[0].is_today && days[0].label == DayLabel::Today);
    assert_eq!(days[1].label, DayLabel::Tomorrow);
}

// ---- writes the cache does not take -----------------------------------------------------------

/// Opens a 3-channel guide whose first programs answer is held; `injure` then changes the cache
/// so that the write of that answer is not stored.
fn held_write(injure: impl FnOnce(&Rig)) -> Rig {
    let r = rig(GuideScope::PerChannel, 3);
    r.fake.hold.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Open);
    wait_for("first call", || r.fake.calls().len() == 1);
    injure(&r);
    r.fake.gate(0).open();
    wait_for("live", || live(&r));
    r
}

fn assert_served_but_not_cached(r: &Rig) {
    let rows = r.vm.rows(0, 3);
    assert!(
        rows.iter().all(|row| row.loaded && !row.cells.is_empty()),
        "the fetched programs are shown: {rows:?}"
    );
    let w = r.vm.window().window;
    let ids: Vec<ChannelId> = (0..3).map(|i| ChannelId(format!("c{i:03}"))).collect();
    assert!(
        r.cache.programs(&scope(), &ids, w.origin, w.end).is_empty(),
        "nothing was written"
    );
    assert!(
        r.cache
            .slot_state(&scope(), &ids, w.origin, w.end)
            .iter()
            .all(|s| s.fetched.is_none()),
        "no slot counts as fetched"
    );
    assert_eq!(
        r.fake.calls().len(),
        1,
        "the same answer is not fetched again"
    );
}

#[test]
fn programs_the_cache_refuses_while_offline_are_still_shown_and_not_marked_cached() {
    let r = held_write(|r| r.cache.set_offline(true));
    assert_served_but_not_cached(&r);
}

#[test]
fn row_texts_read_the_programs_the_cache_refused_like_the_rows_do() {
    let r = held_write(|r| r.cache.set_offline(true));
    let row = &r.vm.rows(0, 3)[1];
    assert!(row.cells.len() > 1, "the row shows programs from memory");
    let t = r.vm.row_texts(1, None).unwrap();
    assert!(
        t.after_text
            .as_deref()
            .is_some_and(|x| x.starts_with("Danach ") && !x.contains("keine Daten")),
        "{t:?}"
    );
    let now = r.clock.ms();
    let t = r.vm.row_texts(1, Some(now)).unwrap();
    assert!(t.range_text.is_some(), "a chosen time has its range: {t:?}");
}

#[test]
fn programs_dropped_by_a_newer_cache_generation_are_still_shown_and_not_marked_cached() {
    let r = held_write(|r| {
        r.cache.begin_refresh(&scope());
    });
    assert_served_but_not_cached(&r);
}

#[test]
fn a_channel_list_the_cache_drops_replaces_the_stale_stored_one_in_the_view() {
    // The cache holds an older list of 2 channels, 20 minutes old: the guide refreshes.
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    let seed = cache.begin_refresh(&scope());
    let old: Vec<Channel> = (0..2)
        .map(|i| {
            Channel::new(
                &format!("old{i:03}"),
                &(i + 1).to_string(),
                "Old",
                TuneRef::Jellyfin {
                    item_id: format!("old{i:03}"),
                },
            )
        })
        .collect();
    cache.put_channels(&seed, &old).unwrap();
    clock.set(clock.ms() + 20 * MIN);
    let r = rig_on(&clock, cache, GuideScope::PerChannel, 3, Arc::new(Berlin));
    r.fake.hold_channels.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Open);
    wait_for("channel call", || {
        r.fake.channel_calls.load(Ordering::SeqCst) == 1
    });
    // Another refresh of the scope begins: the write of this list is dropped.
    r.cache.begin_refresh(&scope());
    r.fake.channel_gate.open();
    wait_for("fresh list", || r.vm.window().channels == 3);
    wait_for("live", || live(&r));
    assert!(r.vm.rows(0, 3).iter().all(|row| row.loaded));
    assert_eq!(
        r.cache.channels(&scope()).len(),
        2,
        "the cache kept the old list"
    );
}

#[test]
fn a_failed_page_fetch_while_live_is_retried_on_the_next_tick() {
    let r = rig(GuideScope::PerChannel, 160);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    r.vm.send(GuideIntent::Visible(true));
    r.fake.fail_programs.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 100,
        count: 5,
    });
    wait_for("failed call", || r.fake.calls().len() == 2);
    wait_for("finished", || r.fake.finished.load(Ordering::SeqCst) == 2);
    assert!(!r.vm.rows(100, 1)[0].loaded);
    r.fake.fail_programs.store(false, Ordering::SeqCst);
    r.clock.set(r.clock.ms() + MIN);
    r.ticker.release(1);
    wait_for("retry", || r.fake.calls().len() == 3);
    wait_for("rows", || r.vm.rows(100, 1)[0].loaded);
}

fn first_row_has_programs(r: &Rig) -> bool {
    r.vm.rows(0, 1)[0]
        .cells
        .iter()
        .any(|c| matches!(c.kind, swiftly_livetv::CellKind::Program(_)))
}

#[test]
fn an_empty_programs_answer_keeps_the_cached_guide() {
    let r = rig(GuideScope::PerChannel, 20);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("rows", || live(&r) && first_row_has_programs(&r));
    let calls = r.fake.calls().len();

    r.fake.empty_programs.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Refresh);
    wait_for("second fetch", || r.fake.calls().len() > calls);
    wait_for("answered", || live(&r));
    assert!(first_row_has_programs(&r), "the cache was wiped");
    assert!(r.vm.rows(0, 1)[0].loaded);
}

#[test]
fn an_empty_channel_list_answer_keeps_the_cached_guide() {
    let r = rig(GuideScope::PerChannel, 20);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("rows", || live(&r) && first_row_has_programs(&r));
    assert_eq!(r.vm.window().channels, 20);

    r.fake.empty_channels.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Refresh);
    wait_for("answered", || {
        matches!(
            r.vm.state().state,
            GuideState::Cached {
                refreshing: false,
                ..
            }
        )
    });
    assert_eq!(r.vm.window().channels, 20);
    assert!(first_row_has_programs(&r));
    // The channel list in the cache is untouched too (a reopen shows it).
    assert_eq!(r.cache.channels(&scope()).len(), 20);
}

// ---- reopening the guide: where the focus starts --------------------------------------------

fn opened(n: u32) -> Rig {
    let r = rig(GuideScope::PerChannel, n);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    r
}

fn channel(i: u32) -> ChannelId {
    ChannelId(format!("c{i:03}"))
}

#[test]
fn a_reopened_guide_focuses_the_playing_channels_row() {
    let r = opened(40);
    assert_eq!(r.vm.initial_focus_row(), 0, "nothing known: the first row");
    r.vm.send(GuideIntent::Focused(3));
    assert_eq!(r.vm.initial_focus_row(), 3, "the last focused row");
    r.vm.send(GuideIntent::Playing(Some(channel(27))));
    assert_eq!(r.vm.initial_focus_row(), 27, "the playing channel wins");
    r.vm.send(GuideIntent::Open);
    assert_eq!(r.vm.initial_focus_row(), 27);
    r.vm.send(GuideIntent::Playing(None));
    assert_eq!(
        r.vm.initial_focus_row(),
        3,
        "playback ended: the last row again"
    );
}

#[test]
fn a_playing_channel_that_is_not_in_the_list_falls_back_to_the_last_row() {
    let r = opened(40);
    r.vm.send(GuideIntent::Focused(9));
    r.vm.send(GuideIntent::Playing(Some(channel(999))));
    assert_eq!(r.vm.initial_focus_row(), 9);
    // A focus row past the end (the list shrank) is clamped, never out of range.
    r.vm.send(GuideIntent::Focused(500));
    assert_eq!(r.vm.initial_focus_row(), 39);
}

// ---- rows past the first pages (SP-176) ------------------------------------------------------

/// Whether the row shows real programs: loaded, with at least one cell that is no gap.
fn shows_programs(r: &Rig, row: u32) -> bool {
    r.vm.rows(row, 1).first().is_some_and(|x| {
        x.loaded
            && x.cells
                .iter()
                .any(|c| !matches!(c.kind, swiftly_livetv::CellKind::Gap))
    })
}

#[test]
fn the_focus_on_row_160_of_200_channels_loads_its_programs() {
    let r = opened(200);
    assert!(shows_programs(&r, 0));
    assert!(!shows_programs(&r, 160), "not asked for yet");
    // The Apple TV's and the Android TV's grid only say where the focus rests.
    r.vm.send(GuideIntent::Focused(160));
    wait_for("programs of row 160", || shows_programs(&r, 160));
    wait_for("programs of the last row", || shows_programs(&r, 199));
}

#[test]
fn walking_the_focus_down_200_channels_asks_each_page_once() {
    let r = opened(200);
    for row in 0..=160 {
        r.vm.send(GuideIntent::Focused(row));
    }
    for row in (0..=160).rev() {
        r.vm.send(GuideIntent::Focused(row));
    }
    wait_for("programs of row 160", || shows_programs(&r, 160));
    wait_for("programs of row 100", || shows_programs(&r, 100));
    assert_eq!(r.fake.calls().len(), 3, "three pages, one request each");
}

#[test]
fn a_failed_page_is_not_asked_again_at_every_step_of_the_focus() {
    let r = opened(200);
    r.fake.fail_programs.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Focused(160));
    wait_for("failed call", || {
        r.fake.finished.load(Ordering::SeqCst) == 2
    });
    // Each step waits for what it may have asked, so a repeated request would be counted.
    for row in 150..=170 {
        r.vm.send(GuideIntent::Focused(row));
        r.vm.send(GuideIntent::ScrollTo {
            first_row: row - 4,
            count: 12,
        });
        let asked = r.fake.calls().len();
        wait_for("answers", || {
            r.fake.finished.load(Ordering::SeqCst) >= asked
        });
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(
        r.fake.calls().len() <= 4,
        "{} requests for 21 steps",
        r.fake.calls().len()
    );
}

// ---- 5 000 channels -------------------------------------------------------------------------

#[test]
fn five_thousand_channels_page_in_bounded_requests() {
    let r = rig(GuideScope::PerChannel, 5000);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 20,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    assert_eq!(r.vm.window().channels, 5000);
    assert_eq!(r.fake.calls().len(), 1, "only the shown page");
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 4980,
        count: 20,
    });
    wait_for("last page", || r.fake.calls().len() >= 2);
    wait_for("rows", || r.vm.rows(4999, 1)[0].loaded);
    // The last page and at most its neighbour (prefetch); the 4 800 rows in between never.
    let calls = r.fake.calls();
    assert!(calls.len() <= 3, "{} requests", calls.len());
    assert!(calls[1..].iter().all(|c| c.ids[0].as_str() >= "c4800"));
    assert!(calls.iter().all(|c| c.ids.len() <= 75));
    assert_eq!(r.vm.rows(4990, 100).len(), 10);
    assert!(r.vm.rows(5000, 10).is_empty());
}

/// `SWIFTLY_PERF=1 cargo test --release -p swiftly-vm perf_`; the debug build gets 5x.
#[test]
fn perf_guide_rows_12_of_5000_channels_under_40ms() {
    if !std::env::var("SWIFTLY_PERF").is_ok_and(|v| v == "1") {
        return;
    }
    let budget = if cfg!(debug_assertions) { 200.0 } else { 40.0 };
    let r = rig(GuideScope::PerChannel, 5000);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 2500,
        count: 12,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("rows", || live(&r) && r.vm.rows(2500, 1)[0].loaded);
    let mut ms: Vec<f64> = (0..20)
        .map(|_| {
            let t = std::time::Instant::now();
            let rows = r.vm.rows(2500, 12);
            assert_eq!(rows.len(), 12);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    assert!(ms[10] < budget, "median {} ms", ms[10]);
}

fn refresh_to_cached(r: &Rig) {
    r.vm.send(GuideIntent::Refresh);
    wait_for("answered", || {
        matches!(
            r.vm.state().state,
            GuideState::Cached {
                refreshing: false,
                ..
            }
        )
    });
}

#[test]
fn a_second_empty_channel_list_in_a_row_clears_the_guide() {
    let r = rig(GuideScope::PerChannel, 20);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("rows", || live(&r) && first_row_has_programs(&r));
    r.fake.empty_channels.store(true, Ordering::SeqCst);
    refresh_to_cached(&r);
    assert_eq!(r.vm.window().channels, 20, "one empty answer is ignored");

    r.vm.send(GuideIntent::Refresh);
    wait_for("empty", || r.vm.state().state == GuideState::Empty);
    assert_eq!(r.vm.window().channels, 0);
    assert!(r.cache.channels(&scope()).is_empty());
}

#[test]
fn a_non_empty_channel_list_in_between_resets_the_empty_count() {
    let r = rig(GuideScope::PerChannel, 20);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("rows", || live(&r) && first_row_has_programs(&r));
    r.fake.empty_channels.store(true, Ordering::SeqCst);
    refresh_to_cached(&r);
    r.fake.empty_channels.store(false, Ordering::SeqCst);
    r.vm.send(GuideIntent::Refresh);
    wait_for("live again", || live(&r));
    r.fake.empty_channels.store(true, Ordering::SeqCst);
    refresh_to_cached(&r);
    assert_eq!(r.vm.window().channels, 20, "the count started over");
}

// ---- one row source with the channel list (A1) ---------------------------------------------

type List = Arc<ChannelsVm<LocalFavourites>>;

/// The channel list of `n` channels (ids c000.., numbers 1..) with `sports` on c001 and c003.
fn list_of(n: u32, now: i64) -> List {
    let vm = ChannelsVm::new(LocalFavourites::default(), FavouriteMode::Local);
    vm.send(ChannelsIntent::Open);
    vm.apply(ChannelsInput::Clock(now));
    let channels = (0..n)
        .map(|i| {
            let mut c = Channel::new(
                &format!("c{i:03}"),
                &(i + 1).to_string(),
                &format!("Channel {i}"),
                TuneRef::Jellyfin {
                    item_id: format!("c{i:03}"),
                },
            );
            if i == 1 || i == 3 {
                c.groups = vec!["sports".to_owned()];
            }
            c
        })
        .collect();
    vm.apply(ChannelsInput::Loaded(channels));
    Arc::new(vm)
}

fn cid(s: &str) -> ChannelId {
    ChannelId(s.to_owned())
}

fn row_ids(r: &Rig) -> Vec<String> {
    r.vm.rows(0, 500).into_iter().map(|x| x.channel.0).collect()
}

fn opened_with_list(n: u32) -> (Rig, List) {
    let r = rig(GuideScope::PerChannel, n);
    let list = list_of(n, r.clock.ms());
    r.vm.attach_channel_list(Arc::clone(&list) as _);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    (r, list)
}

#[test]
fn rows_follow_the_channel_list_order_without_hidden_channels() {
    let r = rig(GuideScope::PerChannel, 8);
    let list = list_of(8, r.clock.ms());
    list.send(ChannelsIntent::ToggleFavourite(cid("c005")));
    list.send(ChannelsIntent::Hide(cid("c002"), true));
    r.vm.attach_channel_list(Arc::clone(&list) as _);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let order: Vec<String> = list.state().zap_order().into_iter().map(|c| c.0).collect();
    assert_eq!(order[0], "c005", "favourites first");
    assert!(!order.contains(&"c002".to_owned()));
    assert_eq!(row_ids(&r), order, "the guide rows are the list's order");
    assert_eq!(r.vm.window().channels, 7);
    // The programs are asked for in that order too, never in server page order.
    wait_for("page", || !r.fake.calls().is_empty());
    assert_eq!(r.fake.calls()[0].ids, order);
    let indexes: Vec<u32> = r.vm.rows(0, 10).iter().map(|x| x.index).collect();
    assert_eq!(indexes, (0..7).collect::<Vec<u32>>());
}

/// The channel list, counting how often the guide asks it for the order.
struct Counted(List, AtomicUsize);
impl ChannelList for Counted {
    fn snapshot(&self) -> ChannelsState {
        self.0.state()
    }
    fn zap_order(&self) -> Vec<ChannelId> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.state().zap_order()
    }
    fn send_intent(&self, intent: ChannelsIntent) -> Vec<Effect> {
        self.0.send(intent)
    }
}

/// A page draws forty rows of a list of 500 with every programme's texts: the order of the whole list is worked out once
/// for that, not once or twice per programme.
#[test]
fn the_details_of_many_rows_ask_for_the_order_once() {
    let r = rig(GuideScope::PerChannel, 500);
    r.fake.rich.lock().unwrap().push("c451".into());
    let list = Arc::new(Counted(list_of(500, r.clock.ms()), AtomicUsize::new(0)));
    r.vm.attach_channel_list(Arc::clone(&list) as _);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 440,
        count: 40,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    wait_for("the rows", || r.vm.rows(440, 40).iter().all(|x| x.loaded));

    list.1.store(0, Ordering::SeqCst);
    let rows = r.vm.detailed_rows(440, 40);
    assert_eq!(list.1.load(Ordering::SeqCst), 1);

    let plain = r.vm.rows(440, 40);
    assert_eq!(rows.len(), 40);
    for ((row, details), same) in rows.iter().zip(&plain) {
        assert_eq!(row, same);
        assert_eq!(details.len(), row.cells.len());
        for (i, d) in details.iter().enumerate() {
            let alone = r.vm.cell_detail(row.index, u32::try_from(i).unwrap());
            assert_eq!(*d, alone, "row {} cell {i}", row.index);
        }
    }
    let rich = rows[11].1.iter().flatten().next().expect("a programme");
    assert_eq!(rich.episode_title.as_deref(), Some("Pilot"));
    assert!(
        rich.tune_label.contains("Channel 451"),
        "{}",
        rich.tune_label
    );
}

/// The last start knew six channels and its cache is still fresh, so the guide asks for none. The list gets 300 from the
/// server: the grid shows them all, also after "Favoriten" and back, and loads programs far down (F-279).
#[test]
fn a_guide_opened_from_a_fresh_cache_takes_the_channels_the_list_loaded() {
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    let last_start = rig_on(
        &clock,
        cache.clone(),
        GuideScope::PerChannel,
        6,
        Arc::new(Berlin),
    );
    last_start.vm.send(GuideIntent::Open);
    wait_for("live", || live(&last_start));

    let r = rig_on(&clock, cache, GuideScope::PerChannel, 300, Arc::new(Berlin));
    let list = list_of(6, r.clock.ms());
    r.vm.attach_channel_list(Arc::clone(&list) as _);
    r.vm.send(GuideIntent::Open);
    assert_eq!(row_ids(&r).len(), 6);
    list.apply(ChannelsInput::Loaded(r.fake.channels.clone()));
    // What the list's own load does before it answers.
    let ticket = r.cache.begin_refresh(&scope());
    r.cache.put_channels(&ticket, &r.fake.channels).unwrap();
    r.vm.send(GuideIntent::ListChanged);
    assert_eq!(row_ids(&r).len(), 300);

    list.send(ChannelsIntent::ToggleFavourite(cid("c001")));
    r.vm.send(GuideIntent::Group("favourites".into()));
    assert_eq!(row_ids(&r), ["c001"]);
    r.vm.send(GuideIntent::Group("all".into()));
    assert_eq!(row_ids(&r).len(), 300);
    assert_eq!(r.vm.window().channels, 300);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 200,
        count: 10,
    });
    wait_for("programs far down", || {
        r.vm.rows(200, 10).iter().all(|x| x.loaded)
    });
}

/// The group changes while the channels are still on their way, with six of the last start on screen (F-279).
#[test]
fn a_group_change_while_the_channels_load_keeps_none_of_them_out() {
    let clock = Clk::at(utc(2026, 6, 10, 12, 5));
    let cache = new_cache(&clock);
    let last_start = rig_on(
        &clock,
        cache.clone(),
        GuideScope::PerChannel,
        6,
        Arc::new(Berlin),
    );
    last_start.vm.send(GuideIntent::Open);
    wait_for("live", || live(&last_start));
    // Old enough that the guide asks for itself as well.
    clock.set(clock.ms() + H);

    let r = rig_on(&clock, cache, GuideScope::PerChannel, 300, Arc::new(Berlin));
    r.fake.hold_channels.store(true, Ordering::SeqCst);
    let list = list_of(6, r.clock.ms());
    list.send(ChannelsIntent::ToggleFavourite(cid("c001")));
    r.vm.attach_channel_list(Arc::clone(&list) as _);
    r.vm.send(GuideIntent::Open);
    r.vm.send(GuideIntent::Group("favourites".into()));
    list.apply(ChannelsInput::Loaded(r.fake.channels.clone()));
    r.vm.send(GuideIntent::ListChanged);
    r.vm.send(GuideIntent::Group("all".into()));
    r.fake.channel_gate.open();
    wait_for("live", || live(&r));
    assert_eq!(row_ids(&r).len(), 300);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 200,
        count: 10,
    });
    wait_for("programs far down", || {
        r.vm.rows(200, 10).iter().all(|x| x.loaded)
    });
}

#[test]
fn a_group_chip_filters_the_grid_and_the_list_alike() {
    let (r, list) = opened_with_list(8);
    r.vm.send(GuideIntent::Group("sports".into()));
    assert_eq!(list.state().active_group(), "sports", "one state, not two");
    assert_eq!(row_ids(&r), ["c001", "c003"]);
    assert_eq!(r.vm.body(), GuideBody::Grid);
    // A chip switched on the list shows in the guide.
    list.send(ChannelsIntent::Group("all".into()));
    assert_eq!(row_ids(&r).len(), 8);
    // The programs of the filtered rows are fetched under the new order.
    r.vm.send(GuideIntent::Group("sports".into()));
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 2,
    });
    wait_for("rows loaded", || r.vm.rows(0, 2).iter().all(|x| x.loaded));
}

#[test]
fn favourites_first_follows_the_channel_list() {
    let (r, list) = opened_with_list(6);
    list.send(ChannelsIntent::ToggleFavourite(cid("c004")));
    assert_eq!(row_ids(&r)[0], "c004");
    r.vm.send(GuideIntent::FavouritesFirst(false));
    assert_eq!(row_ids(&r)[0], "c000");
    r.vm.send(GuideIntent::FavouritesFirst(true));
    assert_eq!(row_ids(&r)[0], "c004");
}

#[test]
fn a_group_without_visible_rows_is_an_empty_group_not_an_empty_grid() {
    let (r, list) = opened_with_list(6);
    list.send(ChannelsIntent::Hide(cid("c001"), true));
    list.send(ChannelsIntent::Hide(cid("c003"), true));
    r.vm.send(GuideIntent::Group("sports".into()));
    assert!(row_ids(&r).is_empty());
    assert_eq!(r.vm.window().channels, 0);
    match r.vm.body() {
        GuideBody::EmptyGroup { group, text_key } => {
            assert_eq!(group, "sports");
            assert_eq!(text_key, "In „%@“ läuft gerade kein Sender.");
        }
        other => panic!("expected EmptyGroup, got {other:?}"),
    }
    r.vm.send(GuideIntent::Group("all".into()));
    assert_eq!(r.vm.body(), GuideBody::Grid);
}

#[test]
fn a_channel_hidden_later_loses_its_row_and_the_paging_follows() {
    let (r, list) = opened_with_list(6);
    wait_for("rows loaded", || r.vm.rows(0, 6).iter().all(|x| x.loaded));
    list.send(ChannelsIntent::Hide(cid("c000"), true));
    r.vm.send(GuideIntent::ListChanged);
    assert_eq!(row_ids(&r), ["c001", "c002", "c003", "c004", "c005"]);
    assert_eq!(r.vm.window().channels, 5);
}

#[test]
fn the_guide_without_a_channel_list_keeps_the_server_order() {
    let r = rig(GuideScope::PerChannel, 4);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    assert_eq!(row_ids(&r), ["c000", "c001", "c002", "c003"]);
    assert_eq!(r.vm.body(), GuideBody::Grid);
}

// ---- focus and navigation (A1 item 2, A2) ----------------------------------------------------

fn cell_of(r: &Rig, row: u32, cell: u32) -> (UtcMs, UtcMs) {
    let c = &r.vm.rows(row, 1)[0].cells[cell as usize];
    (c.start, c.end)
}

#[test]
fn up_and_down_keep_the_time_position_across_rows_with_different_cells() {
    let (r, _list) = opened_with_list(4);
    r.fake.two_hour.lock().unwrap().push("c001".into());
    // Drop what the first fetch stored: the rows are fetched again with the longer cells.
    r.vm.send(GuideIntent::Refresh);
    wait_for("refetched", || {
        r.vm.rows(1, 1)[0].cells.first().map(|c| c.end - c.start) == Some(2 * H)
    });
    let w = r.vm.window().window;
    // Row 0 is hourly: cell 3 starts at 15:00 (origin 12:00 UTC). Row 1 has 2 h cells.
    assert_eq!(cell_of(&r, 0, 3).0, w.origin + 3 * H);
    let down = r.vm.neighbour(0, 3, Dir::Down);
    assert_eq!(
        down,
        Neighbour::Cell(Focus { row: 1, cell: 1 }),
        "14:00-16:00 holds 15:00"
    );
    // The time position is kept, not the 14:00 start of the long cell.
    let down = r.vm.neighbour(1, 1, Dir::Down);
    assert_eq!(down, Neighbour::Cell(Focus { row: 2, cell: 3 }));
    let up = r.vm.neighbour(2, 3, Dir::Up);
    assert_eq!(up, Neighbour::Cell(Focus { row: 1, cell: 1 }));
    assert_eq!(r.vm.neighbour(0, 3, Dir::Up), Neighbour::Edge, "first row");
    assert_eq!(r.vm.neighbour(3, 3, Dir::Down), Neighbour::Edge, "last row");
}

#[test]
fn left_and_right_step_one_program_and_page_the_window_at_its_edge() {
    let (r, _list) = opened_with_list(3);
    let w = r.vm.window().window;
    assert_eq!(
        r.vm.neighbour(0, 0, Dir::Right),
        Neighbour::Cell(Focus { row: 0, cell: 1 })
    );
    assert_eq!(
        r.vm.neighbour(0, 1, Dir::Left),
        Neighbour::Cell(Focus { row: 0, cell: 0 })
    );
    let last = u32::try_from(r.vm.rows(0, 1)[0].cells.len() - 1).unwrap();
    // Right at the window end: the next day's window opens and the focus time is the old end.
    match r.vm.neighbour(0, last, Dir::Right) {
        Neighbour::Paged { row, at } => {
            assert_eq!((row, at), (0, w.end));
            let now_w = r.vm.window().window;
            assert_ne!(now_w.origin, w.origin, "the window moved");
            assert!(
                now_w.origin <= at && at < now_w.end,
                "the old end is inside"
            );
            wait_for("next day fetch", || r.fake.calls().len() >= 2);
            assert!(r.vm.cell_at(0, at).is_some());
            // And back: the focus time is the instant before this window.
            match r.vm.neighbour(0, 0, Dir::Left) {
                Neighbour::Paged { row, at: back } => {
                    assert_eq!((row, back), (0, now_w.origin - 1));
                }
                other => panic!("expected a paged window back, got {other:?}"),
            }
        }
        other => panic!("expected a paged window, got {other:?}"),
    }
    // Left at the start of that day goes back; at the first day there is nothing before it.
    let today = r.vm.days()[0].day_start_utc_ms;
    r.vm.send(GuideIntent::Day(today));
    assert_eq!(r.vm.window().window.origin, today);
    assert_eq!(r.vm.neighbour(0, 0, Dir::Left), Neighbour::Edge);
}

#[test]
fn the_guide_opens_on_the_last_channels_airing_cell() {
    let (r, list) = opened_with_list(6);
    // Nothing tuned yet: the first row, the cell that airs now.
    assert_eq!(r.vm.initial_focus(), Focus { row: 0, cell: 0 });
    list.apply(ChannelsInput::Tuned(cid("c003")));
    let f = r.vm.initial_focus();
    assert_eq!(f.row, 3);
    let (s, e) = cell_of(&r, f.row, f.cell);
    assert!(
        s <= r.clock.ms() && r.clock.ms() < e,
        "the cell that airs now"
    );
    // After an hour the airing cell is the next one.
    r.clock.set(r.clock.ms() + H);
    r.vm.send(GuideIntent::Visible(true));
    r.vm.send(GuideIntent::JumpToNow);
    wait_for("rows", || r.vm.rows(3, 1)[0].loaded);
    let f = r.vm.initial_focus();
    let (s, e) = cell_of(&r, f.row, f.cell);
    assert!(s <= r.clock.ms() && r.clock.ms() < e);
}

/// A guide whose rows are there and whose programs (five minutes each, so the airing one is not the first) are still on
/// their way.
fn opened_before_the_programs() -> Rig {
    let r = rig(GuideScope::PerChannel, 6);
    r.fake.dense.store(true, Ordering::SeqCst);
    r.fake.hold.store(true, Ordering::SeqCst);
    r.vm.attach_channel_list(Arc::clone(&list_of(6, r.clock.ms())) as _);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    wait_for("asked", || r.fake.calls().len() == 1);
    r
}

fn programs_arrive(r: &Rig) {
    r.fake.hold.store(false, Ordering::SeqCst);
    r.fake.gate(0).open();
    wait_for("programs", || r.vm.rows(0, 1)[0].cells.len() > 1);
}

fn holds(r: &Rig, f: Focus, t: UtcMs) -> bool {
    let (s, e) = cell_of(r, f.row, f.cell);
    s <= t && t < e
}

#[test]
fn a_focus_set_before_the_programs_arrive_moves_to_what_airs_now() {
    let r = opened_before_the_programs();
    let early = r.vm.initial_focus();
    assert_eq!(early, Focus { row: 0, cell: 0 }, "only a placeholder yet");
    programs_arrive(&r);
    // The cause: the same index is now a program that has ended.
    assert!(cell_of(&r, 0, early.cell).1 <= r.clock.ms());
    let f = r.vm.refocus(early);
    assert_eq!(f.row, 0);
    assert!(holds(&r, f, r.clock.ms()), "the cell that airs now");
    // Still untouched: it goes along with the clock.
    r.clock.set(r.clock.ms() + 5 * MIN);
    assert!(holds(&r, r.vm.refocus(f), r.clock.ms()));
}

#[test]
fn a_moved_focus_keeps_its_time_when_the_rows_change() {
    let r = opened_before_the_programs();
    let early = r.vm.initial_focus();
    programs_arrive(&r);
    let mut f = r.vm.refocus(early);
    for _ in 0..3 {
        f = match r.vm.neighbour(f.row, f.cell, Dir::Right) {
            Neighbour::Cell(next) => next,
            other => panic!("{other:?}"),
        };
    }
    let (at, _) = cell_of(&r, f.row, f.cell);
    assert!(at > r.clock.ms());
    r.clock.set(r.clock.ms() + 5 * MIN);
    assert_eq!(r.vm.refocus(f), f, "the clock does not pull it back");
    // Another index for the same time (cells before it came or went): the time wins.
    let shifted = Focus { row: 0, cell: 0 };
    assert_eq!(r.vm.refocus(shifted), f);
    // The first press before the programs arrived counts as well.
    let r = opened_before_the_programs();
    let _ = r.vm.initial_focus();
    let later = r.clock.ms() + H;
    let early = r.vm.focus_at(0, later).expect("placeholder");
    programs_arrive(&r);
    assert!(holds(&r, r.vm.refocus(early), later));
}

#[test]
fn a_focus_whose_time_is_not_in_the_chosen_day_stays() {
    let (r, _list) = opened_with_list(3);
    let _ = r.vm.initial_focus();
    let tomorrow = r.vm.days()[1].day_start_utc_ms;
    r.vm.send(GuideIntent::Day(tomorrow));
    let shown = Focus { row: 1, cell: 2 };
    assert_eq!(r.vm.refocus(shown), shown);
}

#[test]
fn a_hidden_or_gone_last_channel_opens_on_row_zero() {
    let (r, list) = opened_with_list(6);
    list.apply(ChannelsInput::Tuned(cid("c004")));
    assert_eq!(r.vm.initial_focus().row, 4);
    list.send(ChannelsIntent::Hide(cid("c004"), true));
    r.vm.send(GuideIntent::ListChanged);
    assert_eq!(r.vm.initial_focus().row, 0, "hidden: row 0");
    list.apply(ChannelsInput::Tuned(cid("c999")));
    assert_eq!(r.vm.initial_focus().row, 0, "not in the lineup: row 0");
}

// ---- cell detail and tune (A1 item 3) --------------------------------------------------------

#[test]
fn the_detail_carries_a_ready_meta_line_and_tune_button() {
    let (r, _list) = opened_with_list(3);
    r.fake.rich.lock().unwrap().push("c002".into());
    r.vm.send(GuideIntent::Refresh);
    wait_for("rich rows", || {
        r.vm.cell_detail(2, 0)
            .is_some_and(|d| d.episode_title.is_some())
    });
    let d = r.vm.cell_detail(2, 0).unwrap();
    assert_eq!(d.meta_text, "Drama \u{b7} 1 Std. \u{b7} noch 55 Min.");
    assert_eq!(d.tune_label, "Channel 2 einschalten");
    let d = r.vm.cell_detail(2, 1).unwrap();
    assert!(
        d.meta_text.contains(" \u{b7} in 55 Min."),
        "{}",
        d.meta_text
    );
}

#[test]
fn the_detail_of_an_airing_cell_says_how_long_it_runs_and_a_future_cell_says_when_it_starts() {
    let (r, _list) = opened_with_list(3);
    r.fake.rich.lock().unwrap().push("c002".into());
    r.vm.send(GuideIntent::Refresh);
    wait_for("rich rows", || {
        r.vm.cell_detail(2, 0)
            .is_some_and(|d| d.episode_title.is_some())
    });
    // 12:05 UTC: the 12:00-13:00 program has 55 minutes left.
    let d = r.vm.cell_detail(2, 0).unwrap();
    assert_eq!(d.channel, cid("c002"));
    assert_eq!(d.episode_title.as_deref(), Some("Pilot"));
    assert_eq!(d.genre.as_deref(), Some("Drama"));
    assert_eq!(d.overview.as_deref(), Some("A detective returns home."));
    assert_eq!(d.time_text, "Noch 55 Min.");
    assert!(d.airing);
    // The next program starts 13:00 UTC = 15:00 in Berlin.
    let d = r.vm.cell_detail(2, 1).unwrap();
    assert_eq!(d.time_text, "ab 15:00");
    assert!(!d.airing);
    assert!(r.vm.cell_detail(2, 999).is_none());
    assert!(r.vm.cell_detail(99, 0).is_none());
}

#[test]
fn row_texts_say_what_comes_after_and_the_range_at_a_chosen_time() {
    let (r, _list) = opened_with_list(3);
    let now = r.clock.ms();
    let next_start = r.vm.rows(2, 1)[0].cells[1].start;
    let next_title = r.vm.cell_detail(2, 1).unwrap().title;
    let range0 = r.vm.cell_detail(2, 0).unwrap().time_range;
    let (from, to) = range0.split_once('\u{2013}').unwrap();
    // Airing row: the program after it, with its local start.
    let t = r.vm.row_texts(2, None).unwrap();
    assert_eq!(
        t.after_text.as_deref(),
        Some(
            format!(
                "Danach {} {next_title}",
                r.vm.cell_detail(2, 1)
                    .unwrap()
                    .time_range
                    .split('\u{2013}')
                    .next()
                    .unwrap()
            )
            .as_str()
        )
    );
    assert_eq!(t.range_text, None);
    // A chosen time inside the running program: since .. until.
    let t = r.vm.row_texts(2, Some(now)).unwrap();
    assert_eq!(t.range_text, Some(format!("seit {from}, bis {to}")));
    // A chosen time at the start of the next program: its plain range.
    let t = r.vm.row_texts(2, Some(next_start)).unwrap();
    assert!(
        t.range_text
            .as_deref()
            .is_some_and(|x| x.contains('\u{2013}') && !x.starts_with("seit"))
    );
    assert!(r.vm.row_texts(99, None).is_none());
}

#[test]
fn ok_on_a_cell_that_airs_now_tunes_and_on_a_future_cell_only_shows_the_detail() {
    let (r, _list) = opened_with_list(3);
    match r.vm.activate(1, 0) {
        Activation::Tune(c) => assert_eq!(c, cid("c001")),
        other => panic!("expected Tune, got {other:?}"),
    }
    assert_eq!(r.vm.take_events(), [GuideOut::Tune(cid("c001"))]);
    assert!(r.vm.take_events().is_empty(), "each event once");
    assert!(matches!(r.vm.activate(1, 1), Activation::Detail(_)));
    assert!(r.vm.take_events().is_empty(), "a future cell never tunes");
    assert!(matches!(r.vm.activate(1, 999), Activation::Nothing));
}

#[test]
fn the_cell_that_airs_is_judged_by_the_clock_not_by_a_stale_flag() {
    let (r, _list) = opened_with_list(2);
    // An hour passes without a tick: the first cell has ended, the second airs.
    r.clock.set(r.clock.ms() + H);
    assert!(matches!(r.vm.activate(0, 0), Activation::Detail(_)));
    assert!(matches!(r.vm.activate(0, 1), Activation::Tune(_)));
}

#[test]
fn the_guide_search_is_the_channel_lists_search() {
    let (r, list) = opened_with_list(12);
    r.vm.send(GuideIntent::Search("channel 7".into()));
    assert_eq!(
        list.state().search_hits().channels.len(),
        r.vm.search_hits().len()
    );
    assert!(!r.vm.search_hits().is_empty());
    let hit = r.vm.search_hits()[0];
    assert_eq!(row_ids(&r)[hit as usize], "c007");
    // The same text typed in the list is the guide's.
    list.send(ChannelsIntent::Search("channel 3".into()));
    assert_eq!(row_ids(&r)[r.vm.search_hits()[0] as usize], "c003");
}

// ---- getters never wait for a load ------------------------------------------------------------

/// Calls every getter of the guide once and returns the slowest one (name, time).
fn slowest_getter(vm: &GuideVm<Fake>) -> (&'static str, std::time::Duration) {
    let mut worst = ("", std::time::Duration::ZERO);
    let mut note = |name: &'static str, from: std::time::Instant| {
        let took = from.elapsed();
        if took > worst.1 {
            worst = (name, took);
        }
    };
    let t = std::time::Instant::now();
    let _ = vm.version();
    note("version", t);
    let t = std::time::Instant::now();
    let _ = vm.state();
    note("state", t);
    let t = std::time::Instant::now();
    let _ = vm.window();
    note("window", t);
    let t = std::time::Instant::now();
    let _ = vm.days();
    note("days", t);
    let t = std::time::Instant::now();
    let _ = vm.ruler();
    note("ruler", t);
    let t = std::time::Instant::now();
    let _ = vm.now_line_min();
    note("now_line_min", t);
    let t = std::time::Instant::now();
    let _ = vm.initial_focus_row();
    note("initial_focus_row", t);
    let t = std::time::Instant::now();
    let _ = vm.rows(0, 8);
    note("rows", t);
    let t = std::time::Instant::now();
    let _ = vm.body();
    note("body", t);
    let t = std::time::Instant::now();
    let _ = vm.search_hits();
    note("search_hits", t);
    let t = std::time::Instant::now();
    let _ = vm.cell_at(0, 0);
    note("cell_at", t);
    let t = std::time::Instant::now();
    let _ = vm.cell_detail(0, 0);
    note("cell_detail", t);
    worst
}

const GETTER_BUDGET: std::time::Duration = std::time::Duration::from_millis(50);

#[test]
fn getters_answer_at_once_while_a_slow_guide_loads() {
    let r = rig(GuideScope::PerChannel, 150);
    r.fake.delay_ms.store(2000, Ordering::SeqCst);
    let started = std::time::Instant::now();
    r.vm.send(GuideIntent::Open);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 20,
    });
    let mut polls = 0;
    while started.elapsed() < std::time::Duration::from_millis(1200) {
        let (name, took) = slowest_getter(&r.vm);
        assert!(took < GETTER_BUDGET, "{name} took {took:?} while loading");
        assert!(!live(&r), "a 2 s load cannot be done after {polls} polls");
        polls += 1;
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    wait_for("the loaded guide", || live(&r));
    assert!(!r.vm.rows(0, 20).is_empty());
}

#[test]
fn getters_answer_at_once_while_a_big_answer_is_written_to_the_cache() {
    let r = rig(GuideScope::PerChannel, 150);
    r.fake.dense.store(true, Ordering::SeqCst);
    let started = std::time::Instant::now();
    r.vm.send(GuideIntent::Open);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 20,
    });
    let mut worst = ("", std::time::Duration::ZERO);
    while !live(&r) {
        let w = slowest_getter(&r.vm);
        if w.1 > worst.1 {
            worst = w;
        }
        std::thread::yield_now();
    }
    let whole_write = started.elapsed();
    for _ in 0..200 {
        let w = slowest_getter(&r.vm);
        if w.1 > worst.1 {
            worst = w;
        }
        std::thread::yield_now();
    }
    // A getter may wait for the write step that is running (a few channels, one transaction), never
    // for the whole answer. On an idle host that is far below the budget; on a starved host the
    // writer is descheduled while it holds the connection and every wait grows with the whole
    // write, so the allowance is the larger of the budget and a quarter of the write itself.
    let allowed = GETTER_BUDGET.max(whole_write / 4);
    assert!(
        worst.1 < allowed,
        "{} took {:?} while the cache was written (allowed {allowed:?}, whole write {whole_write:?})",
        worst.0,
        worst.1
    );
}

#[test]
fn the_detail_carries_the_time_range_and_a_lower_case_remaining_phrase_while_airing() {
    let (r, _list) = opened_with_list(3);
    let d = r.vm.cell_detail(2, 0).unwrap();
    assert_eq!(d.time_range, "14:00\u{2013}15:00");
    assert_eq!(d.remaining_inline.as_deref(), Some("noch 55 Min."));
    assert_eq!(d.time_text, "Noch 55 Min.", "the capitalised form stays");
    let d = r.vm.cell_detail(2, 1).unwrap();
    assert_eq!(d.time_range, "15:00\u{2013}16:00");
    assert_eq!(d.remaining_inline, None);
}

#[test]
fn the_day_menu_names_today_tomorrow_and_then_the_weekday_with_the_date() {
    let clock = Clk::at(utc(2026, 3, 28, 22, 30));
    let r = rig_on(
        &clock,
        new_cache(&clock),
        GuideScope::PerChannel,
        3,
        Arc::new(Berlin),
    );
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let days = r.vm.days();
    assert_eq!(r.vm.day_title(&days[0]), "Heute");
    assert_eq!(r.vm.day_title(&days[1]), "Morgen");
    // 2026-03-30 is a Monday.
    assert_eq!(r.vm.day_title(&days[2]), "Mo 30.3.");
}

// ---- a failed first load --------------------------------------------------------------------

/// Opens a guide whose server does not answer yet; the first load fails with nothing cached.
fn opened_while_down() -> Rig {
    let r = rig(GuideScope::PerChannel, 5);
    r.fake.set_server_down(true);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 5,
    });
    r.vm.send(GuideIntent::Open);
    r.vm.send(GuideIntent::Visible(true));
    wait_for("failed", || {
        matches!(r.vm.state().state, GuideState::Stale { fetched: 0, .. })
    });
    r.fake.set_server_down(false);
    r
}

#[test]
fn a_guide_whose_first_load_failed_loads_when_the_page_opens_again() {
    let r = opened_while_down();
    r.vm.send(GuideIntent::Visible(false));
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    assert!(r.vm.rows(0, 5).iter().all(|row| row.loaded));
}

#[test]
fn an_offline_guide_loads_when_the_page_opens_again() {
    let r = rig(GuideScope::PerChannel, 5);
    r.fake.set_offline(true);
    r.vm.send(GuideIntent::Open);
    wait_for("offline", || {
        matches!(r.vm.state().state, GuideState::Offline { .. })
    });
    r.fake.set_offline(false);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    assert_eq!(r.vm.rows(0, 5).len(), 5);
}

#[test]
fn a_guide_whose_first_load_failed_tries_again_while_it_is_on_screen() {
    let r = opened_while_down();
    r.clock.set(r.clock.ms() + MIN);
    r.ticker.release(1);
    wait_for("live", || live(&r));
    assert_eq!(r.vm.rows(0, 5).len(), 5);
}

/// F-42: the guide asked for the channels only after two slow answers, when the list of the channel rows was half way.
#[test]
fn the_guide_asks_for_the_channels_without_waiting_for_the_availability() {
    let r = rig(GuideScope::PerChannel, 5);
    r.fake.hold_availability.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::Open);
    wait_for("the channel call", || {
        r.fake.channel_calls.load(Ordering::SeqCst) == 1
    });
    assert_eq!(r.vm.state().state, GuideState::Loading);
    r.fake.availability_gate.open();
    wait_for("live", || live(&r));
    assert_eq!(r.fake.channel_calls.load(Ordering::SeqCst), 1);
}

/// F-249: "Aktualisieren" stayed over a guide whose programs had long come with a later try.
#[test]
fn a_guide_whose_programs_came_with_a_later_try_is_no_longer_stale() {
    let r = rig(GuideScope::PerChannel, 160);
    r.fake.fail_programs.store(true, Ordering::SeqCst);
    r.vm.send(GuideIntent::ScrollTo {
        first_row: 0,
        count: 10,
    });
    r.vm.send(GuideIntent::Open);
    r.vm.send(GuideIntent::Visible(true));
    wait_for("failed", || {
        matches!(r.vm.state().state, GuideState::Stale { .. })
    });
    // Still failing: the button stays.
    r.clock.set(r.clock.ms() + MIN);
    r.ticker.release(1);
    wait_for("second failure", || {
        r.fake.finished.load(Ordering::SeqCst) == 2
    });
    assert!(matches!(r.vm.state().state, GuideState::Stale { .. }));
    r.fake.fail_programs.store(false, Ordering::SeqCst);
    r.clock.set(r.clock.ms() + MIN);
    r.ticker.release(1);
    wait_for("rows", || r.vm.rows(0, 1)[0].loaded);
    wait_for("live", || live(&r));
}

/// F-250: a program that runs past the window has its real end, not the edge of the grid.
#[test]
fn a_cell_cut_by_the_window_knows_when_its_program_ends() {
    let r = rig(GuideScope::PerChannel, 1);
    r.vm.send(GuideIntent::Open);
    wait_for("live", || live(&r));
    let window = r.vm.window().window;
    let ends = window.end + 10 * H;
    let long = Program::new("day", "c000", window.origin, ends, "Day Feature");
    let ticket = r.cache.begin_refresh(&scope());
    r.cache
        .put_programs(
            &ticket,
            &[ChannelId("c000".into())],
            window.origin,
            window.end,
            &[long],
        )
        .unwrap();
    let row = r.vm.rows(0, 1).remove(0);
    let cell = &row.cells[0];
    assert!(cell.clipped_end && cell.airing);
    assert_eq!(cell.end, window.end);
    assert_eq!(r.vm.program_end(&row.channel, cell), ends);
}
