//! The channel list loads itself from a provider: paging, the timer, Refresh, and a stale answer
//! never replacing a newer one.
#![allow(clippy::unwrap_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use common::script::wait_for;
use common::{Gate, Pool, pool};
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::provider::{Page, SessionIds};
use swiftly_livetv::{
    Availability, Channel, ChannelId, ChannelPage, CloseRef, FavOrigin, GuideFailure, GuideScope,
    LiveStreamHandle, LiveTvProvider, Program, ProgramId, ServerFamily, TuneFailure, TuneRef,
    UtcMs,
};
use swiftly_vm::channels_vm::{ChannelsIntent as Do, ChannelsVm, FavouriteMode, ListView};
use swiftly_vm::{Clock, Sleeper};

const MIN: i64 = 60_000;

struct Clk(Mutex<i64>);
impl Clock for Clk {
    fn now(&self) -> f64 {
        *self.0.lock().unwrap() as f64 / 1000.0
    }
}

#[derive(Default)]
struct Ticker(Arc<Mutex<(u64, u64, Vec<Waker>)>>);
impl Ticker {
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
        _seconds: f64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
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

fn lineup(prefix: &str, n: u32) -> Vec<Channel> {
    (0..n)
        .map(|i| {
            Channel::new(
                &format!("{prefix}{i:03}"),
                &(i + 1).to_string(),
                &format!("{prefix} {i}"),
                TuneRef::Jellyfin {
                    item_id: format!("{prefix}{i:03}"),
                },
            )
        })
        .collect()
}

/// The first channel call answers `first`, every later one `later`; a call waits for its gate
/// when `hold` lists its index.
struct Fake {
    first: Vec<Channel>,
    later: Vec<Channel>,
    hold: Vec<usize>,
    gates: Mutex<HashMap<usize, Arc<Gate>>>,
    list_calls: AtomicUsize,
    page_calls: AtomicUsize,
}

impl Fake {
    fn new(first: Vec<Channel>, later: Vec<Channel>, hold: Vec<usize>) -> Arc<Self> {
        Arc::new(Self {
            first,
            later,
            hold,
            gates: Mutex::new(HashMap::new()),
            list_calls: AtomicUsize::new(0),
            page_calls: AtomicUsize::new(0),
        })
    }
    fn gate(&self, i: usize) -> Arc<Gate> {
        Arc::clone(self.gates.lock().unwrap().entry(i).or_default())
    }
}

impl LiveTvProvider for Fake {
    fn family(&self) -> ServerFamily {
        ServerFamily::Jellyfin
    }
    fn guide_scope(&self) -> GuideScope {
        GuideScope::PerChannel
    }
    async fn availability(&self) -> Result<Availability, GuideFailure> {
        Err(GuideFailure::Server)
    }
    async fn channels(&self, page: Page) -> Result<ChannelPage, GuideFailure> {
        // A list load starts with its first page (start 0): that is the call that counts.
        let call = if page.start == 0 {
            self.list_calls.fetch_add(1, Ordering::SeqCst)
        } else {
            self.list_calls.load(Ordering::SeqCst) - 1
        };
        self.page_calls.fetch_add(1, Ordering::SeqCst);
        if self.hold.contains(&call) {
            self.gate(call).wait().await;
        }
        let all = if call == 0 { &self.first } else { &self.later };
        let start = (page.start as usize).min(all.len());
        let end = (start + page.limit as usize).min(all.len());
        Ok(ChannelPage {
            channels: all[start..end].to_vec(),
            start: u32::try_from(start).unwrap(),
            total: Some(u32::try_from(all.len()).unwrap()),
        })
    }
    async fn programs(
        &self,
        _c: &[ChannelId],
        _f: UtcMs,
        _t: UtcMs,
        _g: u64,
    ) -> Result<Vec<Program>, GuideFailure> {
        Ok(Vec::new())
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
    vm: ChannelsVm<LocalFavourites>,
    fake: Arc<Fake>,
    clock: Arc<Clk>,
    ticker: Arc<Ticker>,
}

fn rig(fake: Arc<Fake>) -> Rig {
    let clock = Arc::new(Clk(Mutex::new(1_000_000_000_000)));
    let ticker = Arc::new(Ticker::default());
    let vm = ChannelsVm::new(LocalFavourites::new(), FavouriteMode::Local)
        .with_provider(
            Arc::clone(&fake),
            Arc::new(Pool(pool())),
            Arc::clone(&clock) as Arc<dyn Clock>,
        )
        .with_loading(Arc::clone(&ticker) as Arc<dyn Sleeper>);
    Rig {
        vm,
        fake,
        clock,
        ticker,
    }
}

fn count(vm: &ChannelsVm<LocalFavourites>) -> usize {
    vm.state().rows(0, 1000).len()
}

#[test]
fn open_loads_every_page_by_itself() {
    let r = rig(Fake::new(lineup("a", 160), Vec::new(), Vec::new()));
    r.vm.send(Do::Open);
    wait_for("all 160 channels", || count(&r.vm) == 160);
    assert_eq!(r.fake.page_calls.load(Ordering::SeqCst), 3, "75 + 75 + 10");
    assert_eq!(r.vm.state().view(), ListView::Rows);
}

#[test]
fn a_stale_load_never_overwrites_a_newer_one() {
    let r = rig(Fake::new(lineup("old", 3), lineup("new", 5), vec![0]));
    r.vm.send(Do::Open);
    wait_for("the first load to start", || {
        r.fake.list_calls.load(Ordering::SeqCst) == 1
    });
    r.vm.send(Do::Refresh);
    wait_for("the second load to land", || count(&r.vm) == 5);
    r.fake.gate(0).open();
    wait_for("the old load to finish", || {
        r.fake.page_calls.load(Ordering::SeqCst) >= 2
    });
    // Give the stale answer every chance to land.
    for _ in 0..50 {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let names: Vec<String> =
        r.vm.state()
            .rows(0, 10)
            .into_iter()
            .map(|row| row.channel.id.0)
            .collect();
    assert_eq!(names.len(), 5);
    assert!(names.iter().all(|n| n.starts_with("new")), "{names:?}");
}

#[test]
fn the_timer_refreshes_after_five_minutes() {
    let r = rig(Fake::new(lineup("a", 2), lineup("b", 4), Vec::new()));
    r.vm.send(Do::Open);
    wait_for("the first load", || count(&r.vm) == 2);
    // One tick a minute: nothing yet.
    *r.clock.0.lock().unwrap() += MIN;
    r.ticker.release(1);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(r.fake.list_calls.load(Ordering::SeqCst), 1);
    *r.clock.0.lock().unwrap() += 5 * MIN;
    r.ticker.release(1);
    wait_for("the refresh", || count(&r.vm) == 4);
    assert_eq!(r.fake.list_calls.load(Ordering::SeqCst), 2);
}

#[test]
fn the_shell_fed_input_still_works_next_to_a_provider() {
    let r = rig(Fake::new(Vec::new(), Vec::new(), Vec::new()));
    r.vm.apply(swiftly_vm::channels_vm::ChannelsInput::Loaded(lineup(
        "s", 2,
    )));
    assert_eq!(count(&r.vm), 2);
}
